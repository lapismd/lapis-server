//! Manual run execution over registered executors (SRV-WFL-005).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use chrono_tz::Tz;

use crate::definition::{Action, Definition};
use crate::executor::{ActionContext, CancelToken, EvidenceSink, ExecutorRegistry, Outcome};
use crate::expr::{ErrorKind, Limits, Scope, evaluate_condition};
use crate::render::{bound_output, event_env, render_action, scope_for, stamp_run};
use crate::run::{
    Clock, EvidenceData, MAX_CHAIN_DEPTH, RunId, RunStatus, RunStore, StepStatus, Stream,
    SystemClock, TriggerEvent,
};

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

/// Resolves a plugin action id to what approval must additionally cover.
pub type ActionBinding = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct Engine {
    registry: ExecutorRegistry,
    binding: ActionBinding,
    clock: Arc<dyn Clock>,
    zone: Tz,
    store: Arc<dyn RunStore>,
    limits: Limits,
    vault: serde_json::Value,
}

struct StoreSink<'a> {
    store: &'a dyn RunStore,
    run: &'a str,
    step: &'a str,
    output: Mutex<Option<serde_json::Value>>,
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

    fn note(&self, text: String) {
        self.store.append(self.run, EvidenceData::Note { text });
    }

    fn output(&self, value: serde_json::Value) {
        *self.output.lock().unwrap_or_else(|e| e.into_inner()) = Some(value);
    }
}

impl Engine {
    pub fn new(registry: ExecutorRegistry, store: Arc<dyn RunStore>) -> Self {
        Self {
            registry,
            store,
            binding: Arc::new(|_| None),
            clock: Arc::new(SystemClock),
            zone: Tz::UTC,
            limits: Limits::default(),
            vault: serde_json::Value::Null,
        }
    }

    /// Replaces the step and time budgets for conditions and templates.
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Time source and zone for `run.started_at` and `run.local_date`.
    pub fn with_time(mut self, clock: Arc<dyn Clock>, zone: Tz) -> Self {
        self.clock = clock;
        self.zone = zone;
        self
    }

    /// The host-supplied value expressions read as `vault`.
    pub fn with_vault(mut self, vault: serde_json::Value) -> Self {
        self.vault = vault;
        self
    }

    /// Makes the approval fingerprint cover each plugin action's resolved
    /// operation (SRV-WFL-035).
    pub fn with_action_binding(mut self, binding: ActionBinding) -> Self {
        self.binding = binding;
        self
    }

    /// The fingerprint approval is compared with for `definition`.
    pub fn fingerprint(&self, definition: &Definition) -> String {
        definition.fingerprint_with(self.binding.as_ref())
    }

    pub fn store(&self) -> &Arc<dyn RunStore> {
        &self.store
    }

    /// Records a pending run so a caller can hand out its id before it finishes.
    pub fn create(&self, definition: &Definition, event: TriggerEvent) -> RunId {
        self.store
            .create_run(&definition.name, &self.fingerprint(definition), event)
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
        let fingerprint = self.fingerprint(definition);
        if let Some(reason) = refusal(definition, &ctx, &fingerprint) {
            self.note(id, reason);
            self.store.set_status(id, RunStatus::Skipped);
            return;
        }
        let mut scope = scope_for(&definition.name, id, &ctx.event, &self.vault);
        stamp_run(&mut scope, self.clock.now_ms(), self.zone);
        if let Some(status) = self.check_conditions(id, definition, &scope) {
            self.store.set_status(id, status);
            return;
        }
        self.store.set_status(id, RunStatus::Running);
        let mut env = event_env(&scope.event);
        env.extend([
            ("LAPIS_WORKFLOW_RUN_ID".to_string(), id.to_string()),
            ("LAPIS_WORKFLOW_NAME".to_string(), definition.name.clone()),
            ("LAPIS_WORKFLOW_TRIGGER".to_string(), ctx.event.kind.clone()),
            (
                "LAPIS_WORKFLOW_CHAIN_DEPTH".to_string(),
                ctx.event.chain_depth().to_string(),
            ),
        ]);
        let mut status = RunStatus::Completed;
        for action in &definition.actions {
            if ctx.cancel.is_cancelled() {
                status = RunStatus::Cancelled;
                break;
            }
            let rendered = match render_action(action, &scope, &self.limits) {
                Ok(rendered) => rendered,
                Err(error) => {
                    self.step(id, action, StepStatus::Running, None);
                    let message = format!("template failed: {error}");
                    self.step(id, action, StepStatus::Failed, Some(message));
                    status = RunStatus::Failed;
                    break;
                }
            };
            let (step_status, output) = self.run_action(id, &rendered, &ctx, &env).await;
            match step_status {
                StepStatus::Completed => {
                    if let (Some(output), Some(steps)) = (output, scope.steps.as_object_mut()) {
                        steps.insert(
                            action.id.clone(),
                            serde_json::json!({ "output": bound_output(output) }),
                        );
                    }
                }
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

    /// Evaluates `when`; returns the terminal status if the run must not start.
    fn check_conditions(
        &self,
        run: &str,
        definition: &Definition,
        scope: &Scope,
    ) -> Option<RunStatus> {
        for condition in &definition.when {
            match evaluate_condition(condition, scope, &self.limits) {
                Ok(true) => {}
                Ok(false) => {
                    self.note(run, format!("condition not met: `{condition}`"));
                    return Some(RunStatus::Skipped);
                }
                Err(error) if error.kind == ErrorKind::Limit => {
                    self.note(run, format!("condition `{condition}` hit a limit: {error}"));
                    return Some(RunStatus::Skipped);
                }
                Err(error) => {
                    self.note(run, format!("condition `{condition}` failed: {error}"));
                    return Some(RunStatus::Failed);
                }
            }
        }
        None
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
    ) -> (StepStatus, Option<serde_json::Value>) {
        self.step(run, action, StepStatus::Running, None);
        let Some(executor) = self.registry.get(action.kind()) else {
            let message = format!("no executor registered for kind `{}`", action.kind());
            self.step(run, action, StepStatus::Failed, Some(message));
            return (StepStatus::Failed, None);
        };
        let sink = StoreSink {
            store: self.store.as_ref(),
            run,
            step: &action.id,
            output: Mutex::default(),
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
            let mut retryable = true;
            let (status, output) = match executor.execute(&action_ctx).await {
                Outcome::Succeeded => (StepStatus::Completed, None),
                Outcome::Cancelled => (StepStatus::Cancelled, None),
                Outcome::TimedOut => (StepStatus::Failed, Some("timed out".to_string())),
                Outcome::Failed { message, .. } => (StepStatus::Failed, Some(message)),
                Outcome::Fatal { message } => {
                    retryable = false;
                    (StepStatus::Failed, Some(message))
                }
            };
            if status == StepStatus::Failed && attempt < attempts && retryable {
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
            let produced = sink.output.lock().unwrap_or_else(|e| e.into_inner()).take();
            return (status, produced);
        }
        (StepStatus::Failed, None)
    }
}

fn refusal(definition: &Definition, ctx: &RunContext, fingerprint: &str) -> Option<&'static str> {
    if !definition.enabled {
        Some("the workflow is disabled")
    } else if ctx.event.chain_depth() > MAX_CHAIN_DEPTH {
        Some("the workflow chain is too deep")
    } else if !ctx.trusted {
        Some("the vault is not trusted")
    } else if ctx.approved_fingerprint.as_deref() != Some(fingerprint) {
        Some("the commands are not approved")
    } else {
        None
    }
}
