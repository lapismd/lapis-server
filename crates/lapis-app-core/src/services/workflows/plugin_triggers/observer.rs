//! Baselines of every watched file, one per trigger and path (LN-PLUG-180).
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use lapis_workflow_core::plugin::{Registry, SourceGlob, TriggerDeclaration};
use serde_json::Value;

use super::super::core::Core;
use super::walk::Found;

/// What the engine last accepted for one file.
#[derive(Debug, Clone)]
pub(super) struct Baseline {
    pub hash: String,
    /// The parsed document; absent when the file never parsed.
    pub doc: Option<Value>,
    pub size: u64,
    pub mtime_ms: f64,
}

pub(super) type Key = (String, String);

pub(super) struct Watch {
    pub declaration: TriggerDeclaration,
    pub glob: SourceGlob,
    /// Serialized declaration, so an edited declaration is observed afresh.
    pub shape: String,
}

pub(super) struct Observer {
    pub(super) core: Arc<Core>,
    generation: Option<u64>,
    pub(super) watches: Vec<Watch>,
    pub(super) baselines: HashMap<Key, Baseline>,
    /// Content seen once and waiting for a second look before it counts.
    pub(super) pending: HashMap<Key, String>,
    /// When each pending content was first seen, which bounds when it was written.
    pub(super) first_seen: HashMap<Key, std::time::Instant>,
    /// The content hash whose error was last recorded, so it is recorded once.
    pub(super) failed: HashMap<Key, String>,
    /// Triggers whose files are baselined silently on the next scan.
    pub(super) seeding: HashSet<String>,
    pub(super) seen: HashMap<String, Vec<Found>>,
}

impl Observer {
    pub(super) fn new(core: Arc<Core>) -> Self {
        Self {
            core,
            generation: None,
            watches: Vec::new(),
            baselines: HashMap::new(),
            pending: HashMap::new(),
            first_seen: HashMap::new(),
            failed: HashMap::new(),
            seeding: HashSet::new(),
            seen: HashMap::new(),
        }
    }

    /// Adopts a changed registration: unchanged triggers keep their baselines,
    /// new or edited ones are seeded silently, removed ones are forgotten.
    fn adopt(&mut self, registry: &Registry) {
        let before: HashMap<String, String> = self
            .watches
            .iter()
            .map(|watch| (watch.declaration.id.clone(), watch.shape.clone()))
            .collect();
        self.watches = registry
            .accepted()
            .filter_map(|declaration| {
                let glob =
                    SourceGlob::new(&declaration.source.glob, declaration.namespace()).ok()?;
                Some(Watch {
                    shape: serde_json::to_string(declaration).unwrap_or_default(),
                    declaration: declaration.clone(),
                    glob,
                })
            })
            .collect();
        let current: HashMap<&str, &str> = self
            .watches
            .iter()
            .map(|watch| (watch.declaration.id.as_str(), watch.shape.as_str()))
            .collect();
        let kept = |id: &str| {
            current
                .get(id)
                .is_some_and(|shape| before.get(id).map(String::as_str) == Some(*shape))
        };
        self.baselines.retain(|(id, _), _| kept(id));
        self.pending.retain(|(id, _), _| kept(id));
        self.first_seen.retain(|(id, _), _| kept(id));
        self.failed.retain(|(id, _), _| kept(id));
        self.seen.retain(|id, _| kept(id));
        self.seeding = self
            .watches
            .iter()
            .filter(|watch| !kept(&watch.declaration.id))
            .map(|watch| watch.declaration.id.clone())
            .collect();
    }

    pub(super) fn tick(&mut self) {
        let (registry, generation) = {
            let declared = self.core.plugins();
            (declared.registry(), declared.generation())
        };
        if self.generation != Some(generation) {
            self.adopt(&registry);
            self.generation = Some(generation);
            self.core.refresh();
        }
        for index in 0..self.watches.len() {
            self.scan(index);
        }
        self.seeding.clear();
    }
}
