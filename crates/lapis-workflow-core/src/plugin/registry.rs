//! The accepted set of plugin triggers (LN-PLUG-176, LN-PLUG-183).

use std::collections::BTreeMap;

use super::{MAX_PLUGIN_TRIGGERS, MAX_REGISTERED_TRIGGERS, TriggerDeclaration, validate};

/// Declarations the engine accepted, and why it refused the rest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registry {
    accepted: BTreeMap<String, TriggerDeclaration>,
    /// Reason by trigger id for every refused declaration.
    refused: BTreeMap<String, String>,
}

impl Registry {
    /// Validates `declarations`. An id declared more than once is refused for
    /// every declarer and reported against each, so no plugin silently wins.
    pub fn build(declarations: Vec<TriggerDeclaration>) -> Self {
        let mut registry = Self::default();
        let mut by_id: BTreeMap<String, Vec<TriggerDeclaration>> = BTreeMap::new();
        let mut per_plugin: BTreeMap<String, usize> = BTreeMap::new();
        for declaration in declarations {
            let count = per_plugin.entry(declaration.plugin_id.clone()).or_default();
            *count += 1;
            if *count > MAX_PLUGIN_TRIGGERS {
                registry.refuse(
                    &declaration.id,
                    format!(
                        "`{}` declares more than {MAX_PLUGIN_TRIGGERS} triggers",
                        declaration.plugin_id
                    ),
                );
            } else if let Err(reason) = validate(&declaration) {
                registry.refuse(&declaration.id, reason);
            } else {
                by_id
                    .entry(declaration.id.clone())
                    .or_default()
                    .push(declaration);
            }
        }
        for (id, mut group) in by_id {
            if group.len() > 1 {
                let owners: Vec<String> = group
                    .iter()
                    .map(|declaration| format!("`{}`", declaration.plugin_id))
                    .collect();
                registry.refuse(
                    &id,
                    format!("declared more than once, by {}", owners.join(" and ")),
                );
            } else if registry.accepted.len() >= MAX_REGISTERED_TRIGGERS {
                registry.refuse(&id, format!("more than {MAX_REGISTERED_TRIGGERS} triggers"));
            } else if let Some(declaration) = group.pop() {
                registry.accepted.insert(id, declaration);
            }
        }
        registry
    }

    pub fn get(&self, id: &str) -> Option<&TriggerDeclaration> {
        self.accepted.get(id)
    }

    pub fn accepted(&self) -> impl Iterator<Item = &TriggerDeclaration> {
        self.accepted.values()
    }

    /// Why a declaration was refused, keyed by its id.
    pub fn refused(&self) -> &BTreeMap<String, String> {
        &self.refused
    }

    /// The text a definition problem shows for a trigger id that cannot be used.
    pub fn problem(&self, id: &str) -> Option<String> {
        if self.accepted.contains_key(id) {
            return None;
        }
        Some(match self.refused.get(id) {
            Some(reason) => format!("plugin trigger `{id}` was refused: {reason}"),
            None => format!("unknown plugin trigger `{id}`"),
        })
    }

    fn refuse(&mut self, id: &str, reason: String) {
        let reason = match self.refused.get(id) {
            Some(earlier) => format!("{earlier}; {reason}"),
            None => reason,
        };
        self.refused.insert(id.to_string(), reason);
    }
}
