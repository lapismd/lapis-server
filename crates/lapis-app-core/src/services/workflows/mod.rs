//! Vault-owned workflow service (SRV-WFL-008 to SRV-WFL-011, SRV-WFL-020 to SRV-WFL-026).
//!
//! The vault owns one engine, its run history and the tasks executing runs, so
//! work outlives the client that started it and ends when the vault closes.
//! The same owner runs the note-event dispatcher, the schedule and query
//! trigger scheduler, and answers criteria previews.
mod active;
mod approvals;
mod condition;
mod core;
mod criteria;
mod definitions;
mod dispatch;
mod executors;
mod mapping;
mod note_writer;
mod owner;
mod plugin_rate;
mod plugin_actions;
mod plugin_triggers;
mod preview;
mod query_trigger;
mod run_windows;
mod scheduler;
mod state;
mod storage;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, MutexGuard};

use lapis_app_protocol::ErrorCode;
use lapis_app_protocol::workflows::{WorkflowCommand, WorkflowValue};
use lapis_workflow_core::expr::Limits;

use super::{Client, Error, Result, VaultService};

pub(super) use owner::Owner;
pub use storage::WorkflowStorage;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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
    fn workflow_owner(&self) -> Result<Arc<Owner>> {
        // State first, then the owner slot, matching the terminal registry.
        let state = self.vault.lock()?;
        state.require_client(self.id)?;
        state.root.verify_physical_root()?;
        if self.vault.workflow_storage.is_none() {
            return Err(Error::new(
                ErrorCode::Unsupported,
                "Workflows are not enabled",
            ));
        }
        let slot = self.vault.workflows.lock().map_err(|_| Error::closed())?;
        slot.clone().ok_or_else(Error::closed)
    }

    pub fn workflows(&self, command: WorkflowCommand) -> Result<WorkflowValue> {
        let owner = self.workflow_owner()?;
        let value = match command {
            WorkflowCommand::List {} => WorkflowValue::Workflows {
                workflows: owner.list()?,
            },
            WorkflowCommand::Runs { workflow } => WorkflowValue::Runs {
                runs: owner.runs(workflow.as_deref()),
            },
            WorkflowCommand::Run { workflow } => WorkflowValue::Started {
                run_id: owner.start_manual(&workflow)?,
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
                owner.approve(&workflow, &fingerprint)?;
                WorkflowValue::Done {}
            }
            WorkflowCommand::Revoke { workflow } => {
                owner.revoke(&workflow)?;
                WorkflowValue::Done {}
            }
            WorkflowCommand::RegisterPluginTriggers { triggers } => {
                owner.register_plugin_triggers(&triggers)?;
                WorkflowValue::Done {}
            }
            WorkflowCommand::PluginTriggers {} => WorkflowValue::PluginTriggers {
                triggers: owner.plugin_triggers(),
            },
            WorkflowCommand::RegisterPluginActions { actions } => {
                owner.register_plugin_actions(&actions)?;
                WorkflowValue::Done {}
            }
            WorkflowCommand::PluginActions {} => WorkflowValue::PluginActions {
                actions: owner.plugin_actions(),
            },
            WorkflowCommand::EvaluateCondition {
                source,
                scope_sample,
            } => WorkflowValue::ConditionEvaluated {
                result: condition::evaluate(&source, scope_sample, &Limits::default())?,
            },
            WorkflowCommand::CriteriaPreview { criteria, limit } => {
                WorkflowValue::CriteriaPreview {
                    preview: owner.preview(criteria, limit)?,
                }
            }
        };
        self.vault.lock()?.require_client(self.id)?;
        Ok(value)
    }
}
