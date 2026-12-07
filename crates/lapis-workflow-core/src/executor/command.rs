use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use rustix::process::{Pid, Signal, kill_process_group};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use super::{ActionContext, EvidenceSink, Executor, Outcome, Redactor, resolve_cwd};
use crate::run::Stream;

/// Variables passed through from the host; everything else is cleared.
const ENV_ALLOWLIST: [&str; 4] = ["PATH", "LANG", "LC_ALL", "TZ"];
const FALLBACK_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Runs `action.run` with `/bin/sh -c` (SRV-WFL-004).
pub struct CommandExecutor {
    /// Output kept per action; the rest is dropped after one marker.
    pub max_output_bytes: usize,
}

impl Default for CommandExecutor {
    fn default() -> Self {
        Self {
            max_output_bytes: 1024 * 1024,
        }
    }
}

struct Budget {
    limit: usize,
    used: AtomicUsize,
    truncated: AtomicBool,
}

impl Budget {
    fn emit(&self, sink: &dyn EvidenceSink, stream: Stream, text: String) {
        let used = self.used.fetch_add(text.len(), Ordering::SeqCst);
        if used + text.len() <= self.limit {
            sink.log(stream, text);
        } else if !self.truncated.swap(true, Ordering::SeqCst) {
            sink.log(Stream::Stderr, "[output truncated]\n".into());
        }
    }
}

/// Moves the longest valid UTF-8 prefix out of `pending`, keeping an
/// incomplete trailing sequence for the next read.
fn take_text(pending: &mut Vec<u8>) -> String {
    let keep = match std::str::from_utf8(pending) {
        Ok(_) => 0,
        Err(error) if error.error_len().is_none() => pending.len() - error.valid_up_to(),
        Err(_) => 0,
    };
    let ready: Vec<u8> = pending.drain(..pending.len() - keep).collect();
    String::from_utf8_lossy(&ready).into_owned()
}

async fn pump<R: AsyncRead + Unpin>(
    mut reader: R,
    stream: Stream,
    secrets: &[String],
    budget: &Budget,
    sink: &dyn EvidenceSink,
) {
    let mut redactor = Redactor::new(secrets);
    let (mut pending, mut chunk) = (Vec::new(), [0u8; 4096]);
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                pending.extend_from_slice(&chunk[..n]);
                let text = take_text(&mut pending);
                if let Some(out) = redactor.push(&text) {
                    budget.emit(sink, stream, out);
                }
            }
        }
    }
    let tail = String::from_utf8_lossy(&pending).into_owned();
    let rest = redactor.push(&tail).into_iter().chain(redactor.finish());
    for out in rest {
        budget.emit(sink, stream, out);
    }
}

fn kill_group(pid: Option<u32>) {
    if let Some(pid) = pid.and_then(|p| Pid::from_raw(p as i32)) {
        // The group may already be gone; that is the goal, so ignore the result.
        let _ = kill_process_group(pid, Signal::KILL);
    }
}

#[async_trait]
impl Executor for CommandExecutor {
    async fn execute(&self, ctx: &ActionContext<'_>) -> Outcome {
        let Some(script) = ctx.action.run.as_deref() else {
            return Outcome::Failed {
                message: "action has no `run` command".into(),
                exit_code: None,
            };
        };
        let cwd = match resolve_cwd(ctx.vault_root, ctx.action.cwd.as_deref()) {
            Ok(cwd) => cwd,
            Err(message) => {
                return Outcome::Failed {
                    message,
                    exit_code: None,
                };
            }
        };
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg(script)
            .current_dir(cwd)
            .env_clear()
            .env("PATH", FALLBACK_PATH)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true);
        for key in ENV_ALLOWLIST {
            if let Ok(value) = std::env::var(key) {
                command.env(key, value);
            }
        }
        command.envs(ctx.env).envs(&ctx.action.env);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                return Outcome::Failed {
                    message: format!("could not start: {error}"),
                    exit_code: None,
                };
            }
        };
        let pid = child.id();
        let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
            kill_group(pid);
            return Outcome::Failed {
                message: "output pipes unavailable".into(),
                exit_code: None,
            };
        };
        let budget = Budget {
            limit: self.max_output_bytes,
            used: AtomicUsize::new(0),
            truncated: AtomicBool::new(false),
        };
        let pumps = async {
            tokio::join!(
                pump(stdout, Stream::Stdout, ctx.secrets, &budget, ctx.sink),
                pump(stderr, Stream::Stderr, ctx.secrets, &budget, ctx.sink),
            );
        };
        let control = async {
            let ended = tokio::select! {
                status = child.wait() => Ok(status),
                () = tokio::time::sleep(ctx.action.timeout()) => Err(Outcome::TimedOut),
                () = ctx.cancel.cancelled() => Err(Outcome::Cancelled),
            };
            // Stragglers that outlive the shell would hold the pipes open.
            kill_group(pid);
            let status = match ended {
                Ok(status) => status,
                Err(outcome) => {
                    let _ = child.wait().await;
                    return Err(outcome);
                }
            };
            status.map_err(|e| Outcome::Failed {
                message: format!("wait failed: {e}"),
                exit_code: None,
            })
        };
        let ((), result) = tokio::join!(pumps, control);
        match result {
            Ok(status) if status.success() => Outcome::Succeeded,
            Ok(status) => Outcome::Failed {
                message: format!("exited with {status}"),
                exit_code: status.code(),
            },
            Err(outcome) => outcome,
        }
    }
}
