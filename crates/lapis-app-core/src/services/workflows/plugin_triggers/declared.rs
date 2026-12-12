//! Registered plugin triggers, persisted next to approvals (SRV-WFL-028).
use std::path::PathBuf;
use std::sync::Arc;

use lapis_app_protocol::workflows::PluginTriggerDeclaration;
use lapis_workflow_core::plugin::{Registry, TriggerDeclaration};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct File {
    triggers: Vec<TriggerDeclaration>,
}

/// The submitted declarations and what the engine made of them.
pub(in crate::services::workflows) struct Declared {
    path: PathBuf,
    submitted: Vec<TriggerDeclaration>,
    registry: Arc<Registry>,
    generation: u64,
}

/// Wire and engine declarations serialize identically, so one is the other.
pub(in crate::services::workflows) fn from_wire(
    wire: &PluginTriggerDeclaration,
) -> Option<TriggerDeclaration> {
    serde_json::from_value(serde_json::to_value(wire).ok()?).ok()
}

pub(in crate::services::workflows) fn to_wire(
    declaration: &TriggerDeclaration,
) -> Option<PluginTriggerDeclaration> {
    serde_json::from_value(serde_json::to_value(declaration).ok()?).ok()
}

impl Declared {
    /// A missing or unreadable file means no plugin triggers, the safe state.
    pub(in crate::services::workflows) fn load(path: PathBuf) -> Self {
        let submitted = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok())
            .map(|file| file.triggers)
            .unwrap_or_default();
        Self {
            path,
            registry: Arc::new(Registry::build(submitted.clone())),
            submitted,
            generation: 0,
        }
    }

    pub(in crate::services::workflows) fn registry(&self) -> Arc<Registry> {
        self.registry.clone()
    }

    /// Changes whenever a registration replaced the set.
    pub(in crate::services::workflows) fn generation(&self) -> u64 {
        self.generation
    }

    /// Replaces the whole set. The previous set is kept when the write fails.
    pub(in crate::services::workflows) fn replace(
        &mut self,
        submitted: Vec<TriggerDeclaration>,
    ) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&File {
            triggers: submitted.clone(),
        })?;
        super::super::state::write_atomic(&self.path, &bytes)?;
        self.registry = Arc::new(Registry::build(submitted.clone()));
        self.submitted = submitted;
        self.generation += 1;
        Ok(())
    }
}
