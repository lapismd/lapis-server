use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::{
    PluginActionDeclaration, PluginTriggerDeclaration, WORKFLOW_EVIDENCE_PAGE_LIMIT,
    WorkflowCriteria, WorkflowCriteriaPreview, WorkflowEvidencePage, WorkflowRun, WorkflowSummary,
};
use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::run::{RunStatus, RunStore, TriggerEvent};

use super::core::Core;
use super::storage::WorkflowStorage;
use super::{definitions, dispatch, lock, mapping, plugin_actions, plugin_triggers, scheduler};
use crate::services::{Error, Result, VaultService};

const DRAIN_GRACE: Duration = Duration::from_secs(5);

fn clamp_limit(limit: u32) -> usize {
    limit.clamp(1, WORKFLOW_EVIDENCE_PAGE_LIMIT) as usize
}

fn not_found(what: &str) -> Error {
    Error::new(ErrorCode::NotFound, what)
}

/// One vault's workflow runtime: the shared core plus the dispatcher and
/// scheduler tasks, which live and die with the vault.
pub(in crate::services) struct Owner {
    runtime: Mutex<Option<tokio::runtime::Runtime>>,
    pub(super) core: Arc<Core>,
}

impl Owner {
    pub(in crate::services) fn start(
        vault: &Arc<VaultService>,
        storage: &WorkflowStorage,
    ) -> Result<Arc<Self>> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("lapis-workflows")
            .enable_all()
            .build()
            .map_err(|_| Error::new(ErrorCode::Io, "Workflow runtime is unavailable"))?;
        let root = vault.lock()?.root.try_clone()?;
        let core = Arc::new(Core::new(vault, root, storage, runtime.handle().clone()));
        runtime.spawn(dispatch::serve(core.clone()));
        runtime.spawn(scheduler::serve(core.clone()));
        runtime.spawn(plugin_triggers::serve(core.clone()));
        Ok(Arc::new(Self {
            runtime: Mutex::new(Some(runtime)),
            core,
        }))
    }

    pub(super) fn definition(&self, name: &str) -> Result<(Definition, String)> {
        let registry = self.core.plugins().registry();
        let actions = self.core.actions.registry();
        let found = definitions::load(&self.core.root, &registry, &actions)?
            .into_iter()
            .find(|l| l.name == name)
            .ok_or_else(|| not_found("Workflow does not exist"))?;
        match found.definition {
            Ok(definition) => {
                let fingerprint = found
                    .fingerprint
                    .unwrap_or_else(|| definition.fingerprint());
                Ok((definition, fingerprint))
            }
            Err(_) => Err(Error::new(
                ErrorCode::InvalidRequest,
                "Workflow definition is invalid",
            )),
        }
    }

    pub(super) fn list(&self) -> Result<Vec<WorkflowSummary>> {
        let approvals = self.core.approvals();
        let registry = self.core.plugins().registry();
        let actions = self.core.actions.registry();
        Ok(definitions::load(&self.core.root, &registry, &actions)?
            .iter()
            .map(|loaded| mapping::summary(loaded, approvals.get(&loaded.name)))
            .collect())
    }

    pub(super) fn start_manual(&self, name: &str) -> Result<String> {
        let (definition, _) = self.definition(name)?;
        self.core.start(&definition, TriggerEvent::manual())
    }

    pub(super) fn cancel(&self, run_id: &str) -> Result<()> {
        if let Some(token) = lock(&self.core.running).get(run_id) {
            token.cancel();
            self.core
                .store
                .set_status(run_id, RunStatus::CancelRequested);
            return Ok(());
        }
        self.core
            .store
            .get(run_id)
            .map(|_| ())
            .ok_or_else(|| not_found("Run does not exist"))
    }

    pub(super) fn runs(&self, workflow: Option<&str>) -> Vec<WorkflowRun> {
        self.core
            .store
            .list()
            .into_iter()
            .filter(|run| workflow.is_none_or(|name| run.workflow == name))
            .map(mapping::run)
            .collect()
    }

    pub(super) fn evidence(
        &self,
        run_id: &str,
        after: u64,
        limit: u32,
    ) -> Result<WorkflowEvidencePage> {
        let store = &self.core.store;
        let run = store
            .get(run_id)
            .ok_or_else(|| not_found("Run does not exist"))?;
        let rows = store.evidence_after(run_id, after, clamp_limit(limit));
        let next_cursor = rows.last().map_or(after, |row| row.sequence);
        let drained = store.evidence_after(run_id, next_cursor, 1).is_empty();
        Ok(WorkflowEvidencePage {
            run_id: run_id.to_string(),
            evidence: rows.into_iter().map(mapping::evidence).collect(),
            next_cursor,
            finished: run.status.is_terminal() && drained,
        })
    }

    pub(super) fn approve(&self, name: &str, fingerprint: &str) -> Result<()> {
        let (_, current) = self.definition(name)?;
        if current != fingerprint {
            return Err(Error::new(
                ErrorCode::Conflict,
                "Workflow changed since it was listed",
            ));
        }
        self.core.approvals().approve(name, fingerprint)?;
        self.core.refresh();
        Ok(())
    }

    pub(super) fn revoke(&self, name: &str) -> Result<()> {
        self.core.approvals().revoke(name)?;
        self.core.refresh();
        Ok(())
    }

    /// Replaces the registered plugin triggers (LN-PLUG-183). Declarations the
    /// engine refuses stay out of the set and make workflows that name them
    /// definition problems; the call itself succeeds.
    pub(super) fn register_plugin_triggers(
        &self,
        triggers: &[PluginTriggerDeclaration],
    ) -> Result<()> {
        let declarations: Vec<_> = triggers
            .iter()
            .map(plugin_triggers::from_wire)
            .collect::<Option<_>>()
            .ok_or_else(|| {
                Error::new(ErrorCode::InvalidRequest, "A plugin trigger is malformed")
            })?;
        self.core
            .plugins()
            .replace(declarations)
            .map_err(|_| Error::new(ErrorCode::Io, "Plugin triggers could not be saved"))?;
        self.core.refresh();
        Ok(())
    }

    /// The accepted plugin triggers.
    pub(super) fn plugin_triggers(&self) -> Vec<PluginTriggerDeclaration> {
        let registry = self.core.plugins().registry();
        registry
            .accepted()
            .filter_map(plugin_triggers::to_wire)
            .collect()
    }

    /// Replaces the registered plugin actions (SRV-WFL-032). Declarations the
    /// engine refuses stay out of the set and make workflows that name them
    /// definition problems; the call itself succeeds.
    pub(super) fn register_plugin_actions(
        &self,
        actions: &[PluginActionDeclaration],
    ) -> Result<()> {
        let declarations: Vec<_> = actions
            .iter()
            .map(plugin_actions::from_wire)
            .collect::<Option<_>>()
            .ok_or_else(|| Error::new(ErrorCode::InvalidRequest, "A plugin action is malformed"))?;
        self.core
            .actions
            .replace(declarations)
            .map_err(|_| Error::new(ErrorCode::Io, "Plugin actions could not be saved"))?;
        self.core.refresh();
        Ok(())
    }

    /// The accepted plugin actions.
    pub(super) fn plugin_actions(&self) -> Vec<PluginActionDeclaration> {
        self.core
            .actions
            .registry()
            .accepted()
            .filter_map(|resolved| plugin_actions::to_wire(&resolved.declaration))
            .collect()
    }

    /// Runs the preview on the workflow runtime and waits for it, so it works
    /// from any calling thread.
    pub(super) fn preview(
        &self,
        criteria: WorkflowCriteria,
        limit: Option<u32>,
    ) -> Result<WorkflowCriteriaPreview> {
        let (send, receive) = std::sync::mpsc::channel();
        let core = self.core.clone();
        self.core.handle.spawn(async move {
            let _ = send.send(core.preview(criteria, limit).await);
        });
        receive
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| Err(Error::busy()))
    }

    /// Cancels running work, waits briefly for process groups to end, then stops the runtime.
    pub(super) fn shutdown(&self) {
        self.core.cancel_all();
        let deadline = Instant::now() + DRAIN_GRACE;
        while !lock(&self.core.running).is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        // The internal principal holds the vault, so it ends with the workflows.
        self.core.actions.release();
        if let Some(runtime) = lock(&self.runtime).take() {
            runtime.shutdown_background();
        }
    }
}

impl Drop for Owner {
    /// Dropping a runtime inside an async context would panic, so stop it in
    /// the background however the owner ends.
    fn drop(&mut self) {
        let runtime = self
            .runtime
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(runtime) = runtime {
            runtime.shutdown_background();
        }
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
