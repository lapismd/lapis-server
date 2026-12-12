//! Registered plugin actions, persisted next to approvals (SRV-WFL-034).
use std::path::PathBuf;
use std::sync::Arc;

use lapis_app_protocol::workflows::PluginActionDeclaration;
use lapis_workflow_core::plugin::{ActionDeclaration, ActionRegistry};
use serde::{Deserialize, Serialize};

use super::catalog::Native;
use crate::services::plugin_operations::OperationRegistry;

#[derive(Default, Serialize, Deserialize)]
struct File {
    actions: Vec<ActionDeclaration>,
}

/// Wire and engine declarations serialize identically, so one is the other.
pub(in crate::services::workflows) fn from_wire(
    wire: &PluginActionDeclaration,
) -> Option<ActionDeclaration> {
    serde_json::from_value(serde_json::to_value(wire).ok()?).ok()
}

pub(in crate::services::workflows) fn to_wire(
    declaration: &ActionDeclaration,
) -> Option<PluginActionDeclaration> {
    serde_json::from_value(serde_json::to_value(declaration).ok()?).ok()
}

/// The submitted declarations and what the engine made of them.
pub(super) struct Declared {
    path: PathBuf,
    submitted: Vec<ActionDeclaration>,
    registry: Arc<ActionRegistry>,
    /// The operations the registry was resolved against, by address.
    resolved_against: Option<Option<usize>>,
}

fn identity(operations: Option<&Arc<OperationRegistry>>) -> Option<usize> {
    operations.map(|registry| Arc::as_ptr(registry) as usize)
}

fn build(
    submitted: &[ActionDeclaration],
    operations: Option<&Arc<OperationRegistry>>,
) -> Arc<ActionRegistry> {
    let native = operations.map(|registry| Native(registry));
    Arc::new(ActionRegistry::build(
        submitted.to_vec(),
        native
            .as_ref()
            .map(|n| n as &dyn lapis_workflow_core::plugin::OperationCatalog),
    ))
}

impl Declared {
    /// A missing or unreadable file means no plugin actions, the safe state.
    pub(super) fn load(path: PathBuf) -> Self {
        let submitted = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok())
            .map(|file| file.actions)
            .unwrap_or_default();
        Self {
            path,
            registry: Arc::default(),
            submitted,
            resolved_against: None,
        }
    }

    /// The accepted set, resolved again when the host's operations changed.
    pub(super) fn registry(
        &mut self,
        operations: Option<&Arc<OperationRegistry>>,
    ) -> Arc<ActionRegistry> {
        let identity = identity(operations);
        if self.resolved_against != Some(identity) {
            self.registry = build(&self.submitted, operations);
            self.resolved_against = Some(identity);
        }
        self.registry.clone()
    }

    /// Replaces the whole set. The previous set is kept when the write fails.
    pub(super) fn replace(
        &mut self,
        submitted: Vec<ActionDeclaration>,
        operations: Option<&Arc<OperationRegistry>>,
    ) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&File {
            actions: submitted.clone(),
        })?;
        super::super::state::write_atomic(&self.path, &bytes)?;
        self.registry = build(&submitted, operations);
        self.resolved_against = Some(identity(operations));
        self.submitted = submitted;
        Ok(())
    }
}
