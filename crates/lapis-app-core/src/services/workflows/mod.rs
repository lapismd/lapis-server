//! Vault-owned workflow service (SRV-WFL-008 to SRV-WFL-011).
//!
//! The vault owns one engine, its run history and the tasks executing runs, so
//! work outlives the client that started it and ends when the vault closes.
mod approvals;
mod definitions;
mod mapping;

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::{
    WORKFLOW_EVIDENCE_PAGE_LIMIT, WorkflowCommand, WorkflowEvidencePage, WorkflowRun,
    WorkflowSummary, WorkflowValue,
};
use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::engine::{Engine, RunContext};
use lapis_workflow_core::executor::{CancelToken, ExecutorRegistry};
use lapis_workflow_core::run::{MemoryRunStore, RunStore, TriggerEvent};
use uuid::Uuid;

use self::approvals::Approvals;
use super::{Client, Error, Result, VaultService};
use crate::vault::VaultRoot;

const DEFAULT_MAX_RUNS: usize = 200;
const DEFAULT_MAX_RUNNING: usize = 4;
const DRAIN_GRACE: Duration = Duration::from_secs(5);

/// Host storage for workflow approvals and limits. Supplying it is how an
/// operator enables workflows; a runtime without it reports them unsupported.
pub struct WorkflowStorage {
    directory: PathBuf,
    max_runs: usize,
    max_running: usize,
}

impl WorkflowStorage {
    pub fn new(directory: impl Into<PathBuf>) -> io::Result<Self> {
        let directory = directory.into();
        std::fs::create_dir_all(&directory)?;
        Ok(Self {
            directory,
            max_runs: DEFAULT_MAX_RUNS,
            max_running: DEFAULT_MAX_RUNNING,
        })
    }

    pub fn with_limits(mut self, max_runs: usize, max_running: usize) -> Self {
        self.max_runs = max_runs.max(1);
        self.max_running = max_running.max(1);
        self
    }
}

fn clamp_limit(limit: u32) -> usize {
    limit.clamp(1, WORKFLOW_EVIDENCE_PAGE_LIMIT) as usize
}

type Running = Arc<Mutex<HashMap<String, CancelToken>>>;

pub(super) struct Owner {
    runtime: Mutex<Option<tokio::runtime::Runtime>>,
    handle: tokio::runtime::Handle,
    engine: Arc<Engine>,
    store: Arc<MemoryRunStore>,
    running: Running,
    approvals: Mutex<Approvals>,
    root_path: PathBuf,
    max_runs: usize,
    max_running: usize,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn not_found(what: &str) -> Error {
    Error::new(ErrorCode::NotFound, what)
}

impl Owner {
    fn new(vault: Uuid, root_path: PathBuf, storage: &WorkflowStorage) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("lapis-workflows")
            .enable_all()
            .build()
            .map_err(|_| Error::new(ErrorCode::Io, "Workflow runtime is unavailable"))?;
        let store = Arc::new(MemoryRunStore::default());
        Ok(Self {
            handle: runtime.handle().clone(),
            runtime: Mutex::new(Some(runtime)),
            engine: Arc::new(Engine::new(ExecutorRegistry::with_command(), store.clone())),
            store,
            running: Running::default(),
            approvals: Mutex::new(Approvals::load(
                storage.directory.join(format!("{vault}.json")),
            )),
            root_path,
            max_runs: storage.max_runs,
            max_running: storage.max_running,
        })
    }

    fn definition(&self, root: &VaultRoot, name: &str) -> Result<(Definition, String)> {
        let loaded = definitions::load(root)?;
        let found = loaded
            .into_iter()
            .find(|l| l.name == name)
            .ok_or_else(|| not_found("Workflow does not exist"))?;
        match found.definition {
            Ok(definition) => Ok((definition.clone(), definition.fingerprint())),
            Err(_) => Err(Error::new(
                ErrorCode::InvalidRequest,
                "Workflow definition is invalid",
            )),
        }
    }

    fn list(&self, root: &VaultRoot) -> Result<Vec<WorkflowSummary>> {
        let approvals = lock(&self.approvals);
        Ok(definitions::load(root)?
            .iter()
            .map(|loaded| mapping::summary(loaded, approvals.get(&loaded.name)))
            .collect())
    }

    fn start(&self, root: &VaultRoot, name: &str) -> Result<String> {
        let (definition, _) = self.definition(root, name)?;
        let approved = lock(&self.approvals).get(name).map(str::to_owned);
        let cancel = CancelToken::default();
        let id = {
            let mut running = lock(&self.running);
            if running.len() >= self.max_running {
                return Err(Error::busy());
            }
            self.store.prune(self.max_runs.saturating_sub(1));
            let id = self.engine.create(&definition, TriggerEvent::manual());
            running.insert(id.clone(), cancel.clone());
            id
        };
        let context = RunContext {
            vault_root: self.root_path.clone(),
            // The operator enabled workflows by supplying storage for this host.
            trusted: true,
            approved_fingerprint: approved,
            secrets: Vec::new(),
            cancel,
            event: TriggerEvent::manual(),
        };
        let (engine, running, run_id) = (self.engine.clone(), self.running.clone(), id.clone());
        self.handle.spawn(async move {
            engine.execute(&run_id, &definition, context).await;
            lock(&running).remove(&run_id);
        });
        Ok(id)
    }

    fn cancel(&self, run_id: &str) -> Result<()> {
        if let Some(token) = lock(&self.running).get(run_id) {
            token.cancel();
            self.store
                .set_status(run_id, lapis_workflow_core::run::RunStatus::CancelRequested);
            return Ok(());
        }
        self.store
            .get(run_id)
            .map(|_| ())
            .ok_or_else(|| not_found("Run does not exist"))
    }

    fn runs(&self, workflow: Option<&str>) -> Vec<WorkflowRun> {
        self.store
            .list()
            .into_iter()
            .filter(|run| workflow.is_none_or(|name| run.workflow == name))
            .map(mapping::run)
            .collect()
    }

    fn evidence(&self, run_id: &str, after: u64, limit: u32) -> Result<WorkflowEvidencePage> {
        let run = self
            .store
            .get(run_id)
            .ok_or_else(|| not_found("Run does not exist"))?;
        let rows = self.store.evidence_after(run_id, after, clamp_limit(limit));
        let next_cursor = rows.last().map_or(after, |row| row.sequence);
        let drained = self.store.evidence_after(run_id, next_cursor, 1).is_empty();
        Ok(WorkflowEvidencePage {
            run_id: run_id.to_string(),
            evidence: rows.into_iter().map(mapping::evidence).collect(),
            next_cursor,
            finished: run.status.is_terminal() && drained,
        })
    }

    fn approve(&self, root: &VaultRoot, name: &str, fingerprint: &str) -> Result<()> {
        let (_, current) = self.definition(root, name)?;
        if current != fingerprint {
            return Err(Error::new(
                ErrorCode::Conflict,
                "Workflow changed since it was listed",
            ));
        }
        Ok(lock(&self.approvals).approve(name, fingerprint)?)
    }

    fn revoke(&self, name: &str) -> Result<()> {
        Ok(lock(&self.approvals).revoke(name)?)
    }

    /// Cancels running work, waits briefly for process groups to end, then stops the runtime.
    fn shutdown(&self) {
        for token in lock(&self.running).values() {
            token.cancel();
        }
        let deadline = Instant::now() + DRAIN_GRACE;
        while !lock(&self.running).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        if let Some(runtime) = lock(&self.runtime).take() {
            runtime.shutdown_background();
        }
    }
}

impl VaultService {
    pub(super) fn retire_workflows(&self) -> Result<()> {
        let owner = self.workflows.lock().map_err(|_| Error::closed())?.take();
        if let Some(owner) = owner {
            owner.shutdown();
        }
        Ok(())
    }
}

impl Client {
    fn workflow_owner(&self) -> Result<(Arc<Owner>, VaultRoot)> {
        // State first, then the owner slot, matching the terminal registry.
        let state = self.vault.lock()?;
        state.require_client(self.id)?;
        state.root.verify_physical_root()?;
        let storage = self
            .vault
            .workflow_storage
            .clone()
            .ok_or_else(|| Error::new(ErrorCode::Unsupported, "Workflows are not enabled"))?;
        let mut slot = self.vault.workflows.lock().map_err(|_| Error::closed())?;
        if slot.is_none() {
            let owner = Owner::new(self.vault.id, state.root.path().to_path_buf(), &storage)?;
            *slot = Some(Arc::new(owner));
        }
        let owner = slot.clone().ok_or_else(Error::closed)?;
        Ok((owner, state.root.try_clone()?))
    }

    pub fn workflows(&self, command: WorkflowCommand) -> Result<WorkflowValue> {
        let (owner, root) = self.workflow_owner()?;
        let value = match command {
            WorkflowCommand::List {} => WorkflowValue::Workflows {
                workflows: owner.list(&root)?,
            },
            WorkflowCommand::Runs { workflow } => WorkflowValue::Runs {
                runs: owner.runs(workflow.as_deref()),
            },
            WorkflowCommand::Run { workflow } => WorkflowValue::Started {
                run_id: owner.start(&root, &workflow)?,
            },
            WorkflowCommand::Cancel { run_id } => {
                owner.cancel(&run_id)?;
                WorkflowValue::Done {}
            }
            WorkflowCommand::Evidence {
                run_id,
                after,
                limit,
            } => WorkflowValue::Evidence {
                page: owner.evidence(&run_id, after, limit)?,
            },
            WorkflowCommand::Approve {
                workflow,
                fingerprint,
            } => {
                owner.approve(&root, &workflow, &fingerprint)?;
                WorkflowValue::Done {}
            }
            WorkflowCommand::Revoke { workflow } => {
                owner.revoke(&workflow)?;
                WorkflowValue::Done {}
            }
        };
        self.vault.lock()?.require_client(self.id)?;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_pages_are_clamped_to_the_published_limit() {
        assert_eq!(clamp_limit(0), 1);
        assert_eq!(clamp_limit(100), 100);
        assert_eq!(clamp_limit(u32::MAX), 500);
    }
}
