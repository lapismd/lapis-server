use lapis_workflow_core::definition::NoteEvent;
use lapis_workflow_core::run::OwnWrite;

use super::snapshot::Snapshot;

/// A debounced event waiting for its quiet period to pass.
#[derive(Clone)]
pub(super) struct Pending {
    pub event: NoteEvent,
    pub old_path: Option<String>,
    pub due_ms: u64,
    /// Set only while every coalesced change was the same run's own write.
    pub own_write: Option<OwnWrite>,
    pub snapshot: Option<Snapshot>,
}

/// The outcome of folding a newer event into a pending one.
pub(super) enum Merged {
    Keep(Box<Pending>),
    /// A note created and deleted inside one window raises nothing.
    Drop,
}

impl Pending {
    /// Coalesces `next` into `self`; the result is what one run would observe.
    pub(super) fn merge(self, next: Pending) -> Merged {
        use NoteEvent::{Create, Delete, Modify, Rename};
        let event = match (self.event, next.event) {
            (Create, Delete) => return Merged::Drop,
            (Create, Modify | Rename) => Create,
            (Delete, Create) => Modify,
            (Modify | Rename, Delete) => Delete,
            (Rename, Modify) => Rename,
            (_, event) => event,
        };
        let own_write = match (&self.own_write, &next.own_write) {
            (Some(_), Some(latest)) => Some(latest.clone()),
            _ => None,
        };
        Merged::Keep(Box::new(Pending {
            event,
            old_path: next.old_path.or(self.old_path),
            due_ms: self.due_ms.max(next.due_ms),
            own_write,
            snapshot: next.snapshot.or(self.snapshot),
        }))
    }
}
