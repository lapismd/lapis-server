//! Everything a vault's plugin actions share: the declarations, the host's
//! native operations, the internal principal and each run's grant (SRV-WFL-034, SRV-WFL-037).
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use lapis_workflow_core::definition::Definition;
use lapis_workflow_core::plugin::{ActionDeclaration, ActionRegistry};
use sha2::{Digest, Sha256};

use super::catalog::descriptor;
use super::declared::Declared;
use crate::services::plugin_operations::OperationRegistry;
use crate::services::workflows::lock;
use crate::services::workflows::storage::OperationSlot;
use crate::services::{Client, VaultService};

/// The authority one run's plugin actions carry: the permissions of exactly
/// the operations its definition names, fixed when the run starts.
pub(in crate::services::workflows) struct Grant {
    pub snapshot: BTreeMap<String, String>,
    /// Hex digest of the snapshot, recorded in evidence.
    pub digest: String,
}

pub(in crate::services::workflows) struct ActionHub {
    operations: Arc<OperationSlot>,
    declared: Mutex<Declared>,
    vault: Weak<VaultService>,
    client: Mutex<Option<Arc<Client>>>,
    grants: Mutex<HashMap<String, Arc<Grant>>>,
}

impl ActionHub {
    pub(in crate::services::workflows) fn new(
        operations: Arc<OperationSlot>,
        path: PathBuf,
        vault: Weak<VaultService>,
    ) -> Self {
        Self {
            operations,
            declared: Mutex::new(Declared::load(path)),
            vault,
            client: Mutex::new(None),
            grants: Mutex::default(),
        }
    }

    fn declared(&self) -> MutexGuard<'_, Declared> {
        lock(&self.declared)
    }

    pub(in crate::services::workflows) fn operations(&self) -> Option<Arc<OperationRegistry>> {
        self.operations.get()
    }

    /// The accepted actions, resolved against the host's current operations.
    pub(in crate::services::workflows) fn registry(&self) -> Arc<ActionRegistry> {
        let operations = self.operations.get();
        self.declared().registry(operations.as_ref())
    }

    pub(in crate::services::workflows) fn replace(
        &self,
        submitted: Vec<ActionDeclaration>,
    ) -> std::io::Result<()> {
        let operations = self.operations.get();
        self.declared().replace(submitted, operations.as_ref())
    }

    /// What approval additionally covers for `action`: its resolved operation.
    pub(in crate::services::workflows) fn binding(&self, action: &str) -> Option<String> {
        self.registry()
            .get(action)
            .map(|resolved| resolved.binding())
    }

    /// Computes and holds the grant for a run that is about to start.
    pub(in crate::services::workflows) fn grant(&self, run: &str, definition: &Definition) {
        let Some(grant) = self.grant_for(definition) else {
            return;
        };
        lock(&self.grants).insert(run.to_string(), Arc::new(grant));
    }

    fn grant_for(&self, definition: &Definition) -> Option<Grant> {
        let operations = self.operations.get()?;
        let registry = self.registry();
        let permissions: BTreeSet<String> = definition
            .actions
            .iter()
            .filter_map(|action| action.plugin_action_id())
            .filter_map(|id| registry.get(&id))
            .filter_map(|resolved| descriptor(&operations, &resolved.operation_key))
            .map(|descriptor| descriptor.permission.clone())
            .collect();
        if permissions.is_empty() {
            return None;
        }
        let snapshot = operations
            .snapshot(&permissions.into_iter().collect::<Vec<_>>())
            .ok()?;
        let digest = format!("{:x}", Sha256::digest(serde_json::to_vec(&snapshot).ok()?));
        Some(Grant { snapshot, digest })
    }

    pub(in crate::services::workflows) fn grant_of(&self, run: &str) -> Option<Arc<Grant>> {
        lock(&self.grants).get(run).cloned()
    }

    pub(in crate::services::workflows) fn forget(&self, run: &str) {
        lock(&self.grants).remove(run);
    }

    /// The vault's internal principal, attached on first use.
    pub(in crate::services::workflows) fn client(&self) -> Result<Arc<Client>, String> {
        let mut slot = lock(&self.client);
        if let Some(client) = slot.as_ref() {
            return Ok(client.clone());
        }
        let vault = self
            .vault
            .upgrade()
            .ok_or_else(|| "the vault is closed".to_string())?;
        let client = Arc::new(
            vault
                .attach()
                .map_err(|error| format!("the vault is unavailable: {error}"))?,
        );
        *slot = Some(client.clone());
        Ok(client)
    }

    /// Detaches the internal principal when the vault's workflows stop.
    pub(in crate::services::workflows) fn release(&self) {
        let client = lock(&self.client).take();
        lock(&self.grants).clear();
        drop(client);
    }
}
