//! Definitions the triggers act on, reloaded from the vault at most once a second.
use std::sync::Arc;

use lapis_workflow_core::definition::Definition;

use super::core::Core;
use super::definitions;

/// How long a loaded set of definitions is trusted.
const TTL_MS: u64 = 1000;

/// A parsed, enabled and approved workflow.
pub(super) struct Active {
    pub definition: Arc<Definition>,
}

#[derive(Default)]
pub(super) struct Cache {
    loaded_ms: Option<u64>,
    items: Arc<Vec<Active>>,
}

impl Core {
    /// Enabled workflows whose current action text is approved.
    pub(super) fn active(&self) -> Arc<Vec<Active>> {
        let now = self.clock.now_ms();
        let mut cache = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if cache
            .loaded_ms
            .is_some_and(|at| now.saturating_sub(at) < TTL_MS)
        {
            return cache.items.clone();
        }
        cache.loaded_ms = Some(now);
        cache.items = Arc::new(self.load_active());
        cache.items.clone()
    }

    /// Forgets the cache so the next call rereads the vault.
    pub(super) fn refresh(&self) {
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .loaded_ms = None;
    }

    fn load_active(&self) -> Vec<Active> {
        let registry = self.plugins().registry();
        let actions = self.actions.registry();
        let loaded = definitions::load(&self.root, &registry, &actions).unwrap_or_default();
        let approvals = self.approvals.lock().unwrap_or_else(|e| e.into_inner());
        loaded
            .into_iter()
            .filter_map(|file| file.definition.ok().zip(file.fingerprint))
            .filter(|(definition, fingerprint)| {
                definition.enabled && approvals.get(&definition.name) == Some(fingerprint.as_str())
            })
            .map(|(definition, _)| Active {
                definition: Arc::new(definition),
            })
            .collect()
    }
}
