//! Manual run execution over registered executors (SRV-WFL-005).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::definition::{Action, Definition};
use crate::executor::{ActionContext, CancelToken, EvidenceSink, ExecutorRegistry, Outcome};
use crate::run::{EvidenceData, RunId, RunStatus, RunStore, StepStatus, Stream, TriggerEvent};

/// Everything the host decides about one run.
pub struct RunContext {
    pub vault_root: PathBuf,
    /// Workflows never execute in an untrusted vault.
    pub trusted: bool,
    /// Fingerprint the user approved; a mismatch skips the run.
    pub approved_fingerprint: Option<String>,
    pub secrets: Vec<String>,
    pub cancel: CancelToken,
    pub event: TriggerEvent,
}

pub struct Engine {
    registry: ExecutorRegistry,
    store: Arc<dyn RunStore>,
}

struct StoreSink<'a> {
    store: &'a dyn RunStore,
    run: &'a str,
    step: &'a str,
}

impl EvidenceSink for StoreSink<'_> {
    fn log(&self, stream: Stream, text: String) {
        let data = EvidenceData::Log {
            step: Some(self.step.to_string()),
            stream,
            text,
        };
        self.store.append(self.run, data);
    }
}

impl Engine {
    pub fn new(registry: ExecutorRegistry, store: Arc<dyn RunStore>) -> Self {
        Self { registry, store }
    }

    pub fn store(&self) -> &Arc<dyn RunStore> {
        &self.store
    }

    /// Records a pending run so a caller can hand out its id before it finishes.
    pub fn create(&self, definition: &Definition, event: TriggerEvent) -> RunId {
        self.store
            .create_run(&definition.name, &definition.fingerprint(), event)
            .id
    }

    /// Runs every action in order and returns the finished run's id.
    pub async fn run(&self, definition: &Definition, ctx: RunContext) -> RunId {
        let id = self.create(definition, ctx.event.clone());
        self.execute(&id, definition, ctx).await;
        id
    }

    /// Executes a run made by [`Engine::create`] to its terminal state.
    pub async fn execute(&self, id: &str, definition: &Definition, ctx: RunContext) {
        let fingerprint = definition.fingerprint();
        if let Some(reason) = refusal(definition, &ctx, &fingerprint) {
            self.note(id, reason);
            self.store.set_status(id, RunStatus::Skipped);
            return;
        }
        self.store.set_status(id, RunStatus::Running);
        let env = BTreeMap::from([
            ("LAPIS_WORKFLOW_RUN_ID".to_string(), id.to_string()),
            ("LAPIS_WORKFLOW_TRIGGER".to_string(), ctx.event.kind.clone()),
        ]);
        let mut status = RunStatus::Completed;
        for action in &definition.actions {
            if ctx.cancel.is_cancelled() {
                status = RunStatus::Cancelled;
                break;
            }
            match self.run_action(id, action, &ctx, &env).await {
                StepStatus::Completed => {}
                StepStatus::Cancelled => {
                    status = RunStatus::Cancelled;
                    break;
                }
                _ => {
                    status = RunStatus::Failed;
                    break;
                }
            }
        }
        self.store.set_status(id, status);
    }

    fn note(&self, run: &str, text: impl Into<String>) {
        self.store
            .append(run, EvidenceData::Note { text: text.into() });
    }

    fn step(&self, run: &str, action: &Action, status: StepStatus, output: Option<String>) {
        let data = EvidenceData::Step {
            step: action.id.clone(),
            status,
            output,
        };
        self.store.append(run, data);
    }

    async fn run_action(
        &self,
        run: &str,
        action: &Action,
        ctx: &RunContext,
        env: &BTreeMap<String, String>,
    ) -> StepStatus {
        self.step(run, action, StepStatus::Running, None);
        let Some(executor) = self.registry.get(action.kind()) else {
            let message = format!("no executor registered for kind `{}`", action.kind());
            self.step(run, action, StepStatus::Failed, Some(message));
            return StepStatus::Failed;
        };
        let sink = StoreSink {
            store: self.store.as_ref(),
            run,
            step: &action.id,
        };
        let attempts = 1 + action.retry.as_ref().map_or(0, |r| r.max);
        for attempt in 1..=attempts {
            let action_ctx = ActionContext {
                action,
                vault_root: &ctx.vault_root,
                secrets: &ctx.secrets,
                env,
                cancel: &ctx.cancel,
                sink: &sink,
            };
            let (status, output) = match executor.execute(&action_ctx).await {
                Outcome::Succeeded => (StepStatus::Completed, None),
                Outcome::Cancelled => (StepStatus::Cancelled, None),
                Outcome::TimedOut => (StepStatus::Failed, Some("timed out".to_string())),
                Outcome::Failed { message, .. } => (StepStatus::Failed, Some(message)),
            };
            if status == StepStatus::Failed && attempt < attempts {
                self.note(
                    run,
                    format!(
                        "`{}` failed; retrying ({attempt}/{})",
                        action.id,
                        attempts - 1
                    ),
                );
                let backoff = action.retry.as_ref().and_then(|r| r.backoff).map(|b| b.0);
                if let Some(backoff) = backoff {
                    tokio::select! {
                        () = tokio::time::sleep(backoff) => {}
                        () = ctx.cancel.cancelled() => {}
                    }
                }
                continue;
            }
            self.step(run, action, status, output);
            return status;
        }
        StepStatus::Failed
    }
}

fn refusal(definition: &Definition, ctx: &RunContext, fingerprint: &str) -> Option<&'static str> {
    if !definition.enabled {
        Some("the workflow is disabled")
    } else if !ctx.trusted {
        Some("the vault is not trusted")
    } else if ctx.approved_fingerprint.as_deref() != Some(fingerprint) {
        Some("the commands are not approved")
    } else {
        None
    }
}
