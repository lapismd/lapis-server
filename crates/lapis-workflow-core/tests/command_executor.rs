#![cfg(unix)]
mod common;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use common::{Collect, definition};
use lapis_workflow_core::executor::{
    ActionContext, CancelToken, CommandExecutor, Executor, Outcome, Redactor, resolve_cwd,
};

struct Harness {
    dir: tempfile::TempDir,
    cancel: CancelToken,
    cap: Option<usize>,
    secrets: Vec<String>,
}

impl Harness {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        Self {
            dir,
            cancel: CancelToken::default(),
            cap: None,
            secrets: vec![],
        }
    }

    async fn run(&self, yaml: &str) -> (Outcome, String) {
        let def = definition(yaml);
        let sink = Collect::default();
        let env = BTreeMap::new();
        let ctx = ActionContext {
            action: &def.actions[0],
            vault_root: self.dir.path(),
            secrets: &self.secrets,
            env: &env,
            cancel: &self.cancel,
            sink: &sink,
        };
        let mut exec = CommandExecutor::default();
        if let Some(cap) = self.cap {
            exec.max_output_bytes = cap;
        }
        let outcome = exec.execute(&ctx).await;
        (outcome, sink.text())
    }
}

#[tokio::test]
async fn captures_output_and_maps_the_exit_status() {
    let h = Harness::new();
    let (ok, text) = h.run("  - id: a\n    run: echo out; echo err 1>&2\n").await;
    assert_eq!(ok, Outcome::Succeeded);
    assert!(text.contains("out\n") && text.contains("err\n"), "{text}");
    let (bad, _) = h.run("  - id: a\n    run: exit 3\n").await;
    assert!(
        matches!(
            bad,
            Outcome::Failed {
                exit_code: Some(3),
                ..
            }
        ),
        "{bad:?}"
    );
}

#[tokio::test]
async fn clears_the_environment_but_keeps_declared_variables() {
    let h = Harness::new();
    let yaml = "  - id: a\n    run: echo \"${HOME-unset}:$A\"\n    env: { A: b }\n";
    let (outcome, text) = h.run(yaml).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert_eq!(text.trim(), "unset:b");
}

#[tokio::test]
async fn refuses_directories_outside_the_vault_before_spawning() {
    let h = Harness::new();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), h.dir.path().join("sub/escape")).unwrap();
    for cwd in ["/tmp", "../x", "sub/../..", "sub/escape"] {
        let yaml = format!("  - id: a\n    run: touch ran\n    cwd: {cwd}\n");
        let (outcome, _) = h.run(&yaml).await;
        assert!(
            matches!(
                outcome,
                Outcome::Failed {
                    exit_code: None,
                    ..
                }
            ),
            "{cwd}: {outcome:?}"
        );
    }
    assert!(!h.dir.path().join("ran").exists() && !outside.path().join("ran").exists());
    let inside = resolve_cwd(h.dir.path(), Some("sub")).unwrap();
    assert!(inside.ends_with("sub"));
}

#[tokio::test]
async fn a_secret_split_across_reads_never_reaches_evidence() {
    let mut h = Harness::new();
    h.secrets = vec!["secret".into()];
    let yaml = "  - id: a\n    run: printf 'abc sec'; sleep 0.3; printf 'ret def\\n'\n";
    let (outcome, text) = h.run(yaml).await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert!(
        !text.contains("secret") && text.contains("abc *** def"),
        "{text}"
    );
}

#[test]
fn redactor_holds_a_partial_secret_until_it_completes() {
    let mut r = Redactor::new(&["hunter2".to_string()]);
    assert_eq!(r.push("pw hun"), None);
    assert_eq!(r.push("ter2 ok\nrest").as_deref(), Some("pw *** ok\n"));
    assert_eq!(r.finish().as_deref(), Some("rest"));
}

fn alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success()
}

#[tokio::test]
async fn timeout_terminates_the_whole_process_group() {
    let h = Harness::new();
    let yaml = "  - id: a\n    run: sleep 300 & echo $! > pid; wait\n    timeout: 1s\n";
    let started = Instant::now();
    let (outcome, _) = h.run(yaml).await;
    assert_eq!(outcome, Outcome::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(10));
    let pid = std::fs::read_to_string(h.dir.path().join("pid")).unwrap();
    let pid = pid.trim();
    let deadline = Instant::now() + Duration::from_secs(3);
    while alive(pid) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!alive(pid), "background child {pid} survived the timeout");
}

#[tokio::test]
async fn cancellation_ends_a_running_command_promptly() {
    let h = Harness::new();
    let cancel = h.cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        cancel.cancel();
    });
    let started = Instant::now();
    let (outcome, _) = h.run("  - id: a\n    run: sleep 300\n").await;
    assert_eq!(outcome, Outcome::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn output_beyond_the_cap_is_dropped_with_one_marker() {
    let mut h = Harness::new();
    h.cap = Some(1000);
    let (outcome, text) = h
        .run("  - id: a\n    run: yes line | head -c 100000\n")
        .await;
    assert_eq!(outcome, Outcome::Succeeded);
    assert_eq!(
        text.matches("[output truncated]").count(),
        1,
        "{}",
        text.len()
    );
    assert!(text.len() < 1200, "{}", text.len());
}
