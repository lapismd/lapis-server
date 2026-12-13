//! State shared by service calls, the dispatcher and the scheduler.
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use chrono_tz::Tz;
use lapis_app_protocol::ErrorCode;
use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::engine::{Engine, RunContext};
use lapis_workflow_core::executor::CancelToken;
use lapis_workflow_core::run::{
    Clock, EvidenceData, MemoryRunStore, OwnWrite, RunStatus, RunStore, TriggerEvent,
};

use super::active::Cache;
use super::approvals::Approvals;
use super::note_writer::{OwnWrites, VaultNoteWriter};
use super::plugin_rate::PluginRate;
use super::plugin_actions::ActionHub;
use super::plugin_triggers::Declared;
use super::run_windows::RunWindows;
use super::state::TriggerState;
use super::storage::WorkflowStorage;
use super::{executors, lock};
use crate::database::Database;
use crate::services::{Error, Result, VaultService};
use crate::vault::VaultRoot;

pub(super) type Running = Arc<Mutex<HashMap<String, CancelToken>>>;

pub(super) struct Core {
    pub(super) engine: Arc<Engine>,
    pub(super) store: Arc<MemoryRunStore>,
    pub(super) running: Running,
    pub(super) approvals: Mutex<Approvals>,
    pub(super) triggers: Mutex<TriggerState>,
    pub(super) plugins: Mutex<Declared>,
    pub(super) actions: Arc<ActionHub>,
    /// Latest plugin trigger errors as `(trigger id, file, message)`.
    pub(super) plugin_errors: Mutex<VecDeque<(String, String, String)>>,
    pub(super) plugin_poll: std::time::Duration,
    pub(super) active: Mutex<Cache>,
    pub(super) own_writes: Arc<OwnWrites>,
    /// Runs that may write files, for attributing sidecar changes.
    pub(super) windows: Arc<RunWindows>,
    pub(super) plugin_rate: PluginRate,
    pub(super) vault: Weak<VaultService>,
    pub(super) root: VaultRoot,
    pub(super) root_path: PathBuf,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) zone: Tz,
    pub(super) handle: tokio::runtime::Handle,
    pub(super) max_runs: usize,
    pub(super) max_running: usize,
    /// Set when the index changed; query triggers evaluate when they see it.
    pub(super) changed: AtomicBool,
    /// The dispatcher holds its baseline and is watching changes.
    pub(super) dispatching: AtomicBool,
    /// The plugin trigger observer has baselined its files.
    pub(super) plugin_ready: AtomicBool,
}

impl Core {
    pub(super) fn new(
        vault: &Arc<VaultService>,
        root: VaultRoot,
        storage: &WorkflowStorage,
        handle: tokio::runtime::Handle,
    ) -> Self {
        let own_writes = Arc::new(OwnWrites::new(storage.clock.clone()));
        let writer = Arc::new(VaultNoteWriter::new(
            Arc::downgrade(vault),
            own_writes.clone(),
        ));
        let store = Arc::new(MemoryRunStore::default());
        let actions = Arc::new(ActionHub::new(
            storage.operations.clone(),
            storage
                .directory
                .join(format!("{}.plugin-actions.json", vault.id)),
            Arc::downgrade(vault),
        ));
        let binding = actions.clone();
        let engine = Engine::new(executors::registry(&storage.webhook, writer, actions.clone()), store.clone())
            .with_vault(serde_json::json!({ "id": vault.id.to_string() }))
            .with_time(storage.clock.clone(), storage.zone)
            .with_action_binding(Arc::new(move |id| binding.binding(id)));
        Self {
            engine: Arc::new(engine),
            store,
            running: Running::default(),
            approvals: Mutex::new(Approvals::load(
                storage.directory.join(format!("{}.json", vault.id)),
            )),
            triggers: Mutex::new(TriggerState::load(
                storage
                    .directory
                    .join(format!("{}.triggers.json", vault.id)),
            )),
            plugins: Mutex::new(Declared::load(
                storage
                    .directory
                    .join(format!("{}.plugin-triggers.json", vault.id)),
            )),
            actions,
            plugin_errors: Mutex::default(),
            plugin_poll: storage.plugin_poll,
            active: Mutex::default(),
            own_writes,
            windows: Arc::new(RunWindows::new(storage.plugin_poll)),
            plugin_rate: PluginRate::new(),
            vault: Arc::downgrade(vault),
            root_path: root.path().to_path_buf(),
            root,
            clock: storage.clock.clone(),
            zone: storage.zone,
            handle,
            max_runs: storage.max_runs,
            max_running: storage.max_running,
            changed: AtomicBool::new(false),
            dispatching: AtomicBool::new(false),
            plugin_ready: AtomicBool::new(false),
        }
    }

    pub(super) fn approvals(&self) -> MutexGuard<'_, Approvals> {
        lock(&self.approvals)
    }

    pub(super) fn triggers(&self) -> MutexGuard<'_, TriggerState> {
        lock(&self.triggers)
    }

    pub(super) fn plugins(&self) -> MutexGuard<'_, Declared> {
        lock(&self.plugins)
    }

    pub(super) fn plugin_errors(&self) -> MutexGuard<'_, VecDeque<(String, String, String)>> {
        lock(&self.plugin_errors)
    }

    /// The `vault` value conditions read, as the engine gives it to runs.
    pub(super) fn vault_value(&self) -> serde_json::Value {
        match self.vault.upgrade() {
            Some(vault) => serde_json::json!({ "id": vault.id.to_string() }),
            None => serde_json::Value::Null,
        }
    }

    /// Starts one run and returns its id. Fails as busy at the concurrency cap.
    pub(super) fn start(&self, definition: &Definition, event: TriggerEvent) -> Result<String> {
        let approved = self.approvals().get(&definition.name).map(str::to_owned);
        let cancel = CancelToken::default();
        let id = {
            let mut running = lock(&self.running);
            if running.len() >= self.max_running {
                return Err(Error::busy());
            }
            self.store.prune(self.max_runs.saturating_sub(1));
            let id = self.engine.create(definition, event.clone());
            running.insert(id.clone(), cancel.clone());
            self.actions.grant(&id, definition);
            id
        };
        let context = RunContext {
            vault_root: self.root_path.clone(),
            // The operator enabled workflows by supplying storage for this host.
            trusted: true,
            approved_fingerprint: approved,
            secrets: Vec::new(),
            cancel,
            event,
        };
        let writes_files = definition
            .actions
            .iter()
            .any(|action| matches!(action.kind(), "command" | "plugin-action"));
        let windows = self.windows.clone();
        if writes_files {
            windows.open(OwnWrite {
                run_id: id.clone(),
                workflow: definition.name.clone(),
                chain_depth: context.event.chain_depth(),
            });
        }
        let (engine, running, run_id) = (self.engine.clone(), self.running.clone(), id.clone());
        let (definition, actions) = (definition.clone(), self.actions.clone());
        self.handle.spawn(async move {
            engine.execute(&run_id, &definition, context).await;
            lock(&running).remove(&run_id);
            windows.close(&run_id);
            actions.forget(&run_id);
        });
        Ok(id)
    }

    /// A trigger fired: start a run, or record why none started when the
    /// vault is at its run limit.
    pub(super) fn start_triggered(&self, definition: &Definition, event: TriggerEvent) {
        match self.start(definition, event.clone()) {
            Ok(_) => {}
            Err(error) if error.code() == ErrorCode::Busy => self.record_skip(
                definition,
                event,
                "skipped: the vault is at its concurrent run limit",
            ),
            Err(error) => self.record_skip(definition, event, &format!("skipped: {error}")),
        }
    }

    /// Records a run that never started so a trigger problem is never silent.
    pub(super) fn record_skip(&self, definition: &Definition, event: TriggerEvent, reason: &str) {
        self.store.prune(self.max_runs.saturating_sub(1));
        let id = self.engine.create(definition, event);
        self.store.append(
            &id,
            EvidenceData::Note {
                text: reason.into(),
            },
        );
        self.store.set_status(&id, RunStatus::Skipped);
    }

    /// The application database, when it is open.
    pub(super) fn database(&self) -> Option<Database> {
        self.vault.upgrade()?.existing_database()
    }

    pub(super) fn mark_changed(&self) {
        self.changed.store(true, Ordering::Relaxed);
    }

    /// Whether the index changed since the last call.
    pub(super) fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }

    /// Cancels everything that is running.
    pub(super) fn cancel_all(&self) {
        for token in lock(&self.running).values() {
            token.cancel();
        }
    }
}
