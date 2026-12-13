//! Trigger acceptance for SRV-WFL-022 to SRV-WFL-027 against a real vault,
//! database and engine with an injected clock. The index is fed the way the
//! indexer would feed it: write the file, then upsert its record.
mod condition;
mod dispatch;
mod e2e;
mod loop_guard;
mod fake_operations;
mod own_write;
mod plugin_actions;
mod plugin_payloads;
mod plugin_triggers;
mod preview;
mod query;
mod schedule;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use lapis_app_protocol::workflows::*;
use lapis_plugin_services::markdown::{content_hash, read_frontmatter};
use lapis_workflow_core::run::Clock;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::database::Database;
use crate::embedding::host::NativeEmbeddingHost;
use crate::services::{Client, DatabaseStorage, Runtime, VaultService, WorkflowStorage};

pub(super) const START_MS: u64 = 1_700_000_000_000;

pub(super) struct FakeClock(AtomicU64);

impl FakeClock {
    pub(super) fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

pub(super) struct Harness {
    pub operations: Option<Arc<crate::services::plugin_operations::OperationRegistry>>,
    pub vault_dir: tempfile::TempDir,
    pub profile: tempfile::TempDir,
    pub state: tempfile::TempDir,
    pub id: Uuid,
    pub clock: Arc<FakeClock>,
    pub runtime: Arc<Runtime>,
    pub vault: Arc<VaultService>,
    pub client: Client,
    pub db: Database,
}

fn runtime(
    profile: &tempfile::TempDir,
    state: &tempfile::TempDir,
    clock: &Arc<FakeClock>,
    operations: Option<&Arc<crate::services::plugin_operations::OperationRegistry>>,
) -> Arc<Runtime> {
    let database = DatabaseStorage::new(profile.path(), NativeEmbeddingHost::default()).unwrap();
    let mut workflows = WorkflowStorage::new(state.path())
        .unwrap()
        .with_clock(clock.clone())
        .with_timezone(chrono_tz::UTC)
        .with_plugin_poll(Duration::from_millis(50));
    if let Some(operations) = operations {
        workflows = workflows.with_operations(operations.clone());
    }
    Arc::new(Runtime::with_database(database).with_workflows(workflows))
}

impl Harness {
    pub(super) async fn new() -> Self {
        Self::with_operations(None).await
    }

    pub(super) async fn with_operations(
        operations: Option<Arc<crate::services::plugin_operations::OperationRegistry>>,
    ) -> Self {
        let vault_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(vault_dir.path().join(".lapis/workflows")).unwrap();
        let (profile, state) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let clock = Arc::new(FakeClock(AtomicU64::new(START_MS)));
        let id = Uuid::new_v4();
        let (runtime, vault, client, db) =
            Self::open(&vault_dir, &profile, &state, &clock, id, operations.as_ref()).await;
        Self {
            operations,
            vault_dir,
            profile,
            state,
            id,
            clock,
            runtime,
            vault,
            client,
            db,
        }
    }

    async fn open(
        vault_dir: &tempfile::TempDir,
        profile: &tempfile::TempDir,
        state: &tempfile::TempDir,
        clock: &Arc<FakeClock>,
        id: Uuid,
        operations: Option<&Arc<crate::services::plugin_operations::OperationRegistry>>,
    ) -> (Arc<Runtime>, Arc<VaultService>, Client, Database) {
        let runtime = runtime(profile, state, clock, operations);
        let vault = runtime.admit(id, vault_dir.path()).unwrap();
        let client = vault.attach().unwrap();
        let db = vault.database().await.unwrap();
        (runtime, vault, client, db)
    }

    /// Closes the vault and opens it again over the same files, profile and
    /// workflow state, as a process restart would.
    pub(super) async fn restart(&mut self) {
        self.restart_after(0).await;
    }

    /// A restart after the process was down for `down_ms`.
    pub(super) async fn restart_after(&mut self, down_ms: u64) {
        self.runtime.close_vault(self.id).unwrap();
        self.clock.advance(down_ms);
        let (runtime, vault, client, db) = Self::open(
            &self.vault_dir,
            &self.profile,
            &self.state,
            &self.clock,
            self.id,
            self.operations.as_ref(),
        )
        .await;
        (self.runtime, self.vault, self.client, self.db) = (runtime, vault, client, db);
        self.ready().await;
    }

    /// Waits until the dispatcher holds its baseline.
    pub(super) async fn ready(&self) {
        self.until("the dispatcher to start", || {
            let slot = self.vault.workflows.lock().unwrap();
            slot.as_ref().is_some_and(|owner| {
                owner.core.dispatching.load(Ordering::Acquire)
                    && owner.core.plugin_ready.load(Ordering::Acquire)
            })
        })
        .await;
    }

    pub(super) async fn until(&self, what: &str, mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !ready() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Moves the clock forward and lets the dispatcher and scheduler tick.
    pub(super) async fn advance(&self, ms: u64) {
        self.clock.advance(ms);
        tokio::time::sleep(Duration::from_millis(400)).await;
    }

    /// Like `advance`, but waits for the scheduler's one-second tick.
    pub(super) async fn advance_scheduled(&self, ms: u64) {
        self.clock.advance(ms);
        tokio::time::sleep(Duration::from_millis(1300)).await;
    }

    pub(super) fn write_workflow(&self, name: &str, trigger: &str, actions: &str) {
        let text = format!("name: {name}\non:\n  - {trigger}\nactions:\n{actions}");
        std::fs::write(
            self.vault_dir
                .path()
                .join(format!(".lapis/workflows/{name}.yml")),
            text,
        )
        .unwrap();
    }

    /// A workflow whose single action appends a line to `events.log`.
    pub(super) fn logging(&self, name: &str, trigger: &str, line: &str) {
        let actions = format!("  - id: log\n    run: \"echo {line} >> events.log\"\n");
        self.write_workflow(name, trigger, &actions);
        self.approve(name);
    }

    pub(super) fn approve(&self, name: &str) {
        let WorkflowValue::Workflows { workflows } = self.call(WorkflowCommand::List {}) else {
            panic!("workflows");
        };
        let fingerprint = workflows
            .into_iter()
            .find(|w| w.name == name)
            .unwrap()
            .fingerprint
            .unwrap();
        self.call(WorkflowCommand::Approve {
            workflow: name.into(),
            fingerprint,
        });
    }

    pub(super) fn call(&self, command: WorkflowCommand) -> WorkflowValue {
        self.client
            .workflows(command)
            .expect("workflow call succeeds")
    }

    pub(super) fn runs(&self, workflow: &str) -> Vec<WorkflowRun> {
        let WorkflowValue::Runs { runs } = self.call(WorkflowCommand::Runs {
            workflow: Some(workflow.into()),
        }) else {
            panic!("runs");
        };
        runs
    }

    pub(super) fn finished(&self, workflow: &str) -> Vec<WorkflowRun> {
        self.runs(workflow)
            .into_iter()
            .filter(|run| {
                !matches!(
                    run.status,
                    WorkflowRunStatus::Pending | WorkflowRunStatus::Running
                )
            })
            .collect()
    }

    pub(super) async fn wait_runs(&self, workflow: &str, count: usize) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while self.finished(workflow).len() < count {
            if Instant::now() > deadline {
                let runs = self.runs(workflow);
                let detail: Vec<String> = runs
                    .iter()
                    .map(|run| format!("{:?}: {}", run.status, self.evidence(run)))
                    .collect();
                panic!("timed out waiting for {count} finished runs of {workflow}: {detail:#?}");
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Asserts that nothing more starts over a couple of dispatcher ticks.
    pub(super) async fn stays_at(&self, workflow: &str, count: usize) {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let runs = self.runs(workflow);
        let detail: Vec<String> = runs
            .iter()
            .map(|run| format!("{:?}: {}", run.status, self.evidence(run)))
            .collect();
        assert_eq!(runs.len(), count, "{detail:#?}");
    }

    pub(super) fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.vault_dir.path().join("events.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    pub(super) fn disk(&self, path: &str) -> String {
        std::fs::read_to_string(self.vault_dir.path().join(path)).unwrap()
    }

    /// Writes a note and indexes exactly what is on disk.
    pub(super) async fn put(&self, path: &str, text: &str) {
        let full = self.vault_dir.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(&full, text).unwrap();
        self.reindex(path).await;
    }

    /// What the indexer does after a file changes on disk.
    pub(super) async fn reindex(&self, path: &str) {
        let text = self.disk(path);
        self.db
            .upsert_indexed_metadata(record(path, &text))
            .await
            .unwrap();
        self.settle().await;
    }

    /// Lets the dispatcher classify what was just indexed before the clock moves.
    pub(super) async fn settle(&self) {
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    pub(super) async fn remove(&self, path: &str) {
        std::fs::remove_file(self.vault_dir.path().join(path)).unwrap();
        self.db.delete_indexed_file(path).await.unwrap();
        self.settle().await;
    }

    pub(super) async fn rename(&self, old: &str, new: &str) {
        let (old_full, new_full) = (
            self.vault_dir.path().join(old),
            self.vault_dir.path().join(new),
        );
        std::fs::create_dir_all(new_full.parent().unwrap()).unwrap();
        std::fs::rename(old_full, new_full).unwrap();
        self.db.rename_indexed_file(old, new).await.unwrap();
        self.settle().await;
    }

    pub(super) fn evidence(&self, run: &WorkflowRun) -> String {
        let WorkflowValue::Evidence { page } = self.call(WorkflowCommand::Evidence {
            run_id: run.id.clone(),
            after: 0,
            limit: 500,
        }) else {
            panic!("evidence");
        };
        serde_json::to_string(&page.evidence).unwrap()
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Number(_) => "number",
        Value::Bool(_) => "checkbox",
        Value::Array(_) => "multitext",
        _ => "text",
    }
}

/// An index record for `text`, hashed as the indexer hashes it.
pub(super) fn record(
    path: &str,
    text: &str,
) -> lapis_app_protocol::database::indexed::records::CoreIndexedFile {
    let properties = read_frontmatter(text).unwrap_or_default();
    let hash = content_hash(text);
    let tags: Vec<Value> = properties
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|tag| {
            let parts: Vec<&str> = tag.split('/').collect();
            let hierarchy: Vec<String> = (1..=parts.len()).map(|n| parts[..n].join("/")).collect();
            json!({ "path": path, "tag": format!("#{tag}"), "parts": parts, "hierarchy": hierarchy })
        })
        .collect();
    let properties: Vec<Value> = properties
        .iter()
        .map(|(name, value)| json!({ "path": path, "name": name, "inferredType": kind(value), "value": value }))
        .collect();
    serde_json::from_value(json!({
        "file": { "path": path, "normalizedPath": path.to_lowercase(), "extension": ".md",
                  "mtime": 1, "size": text.len(), "hash": hash, "indexed": true },
        "metadata": { "path": path, "hash": hash, "parserVersion": "t1", "metadata": {} },
        "links": [], "tags": tags, "properties": properties,
    }))
    .unwrap()
}
