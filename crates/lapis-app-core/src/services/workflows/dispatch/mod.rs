//! Note-event dispatcher (SRV-WFL-022, SRV-WFL-023).
//!
//! Subscribes to committed index changes, classifies them into create, modify,
//! delete and rename events against a path to hash baseline, debounces each
//! event per workflow trigger and path, and starts a run for every trigger
//! whose filters and criteria hold. Writes made by a run are recognised by
//! content hash and ignored unless the definition opts in.

pub(super) mod classify;
mod fire;
mod matcher;
mod payload;
mod pending;
mod snapshot;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use lapis_app_protocol::database::changes::ChangeSet;
use lapis_workflow_core::definition::{NoteEvent, Trigger};
use tokio::sync::broadcast::{Receiver, error::RecvError};

use self::classify::{Baseline, Change};
use self::pending::{Merged, Pending};
use self::snapshot::{MAX_SNAPSHOTS, Snapshot, capture, snapshot_triggers};
use super::core::Core;
use crate::database::Database;
use crate::services::Result;

/// Quiet period before an event fires when the trigger names none.
pub(super) const DEFAULT_DEBOUNCE: Duration = Duration::from_millis(500);
/// How often due events are flushed while the loop is otherwise idle.
const FLUSH_EVERY: Duration = Duration::from_millis(100);

type Key = (String, usize, String);

pub(super) struct Dispatcher {
    core: Arc<Core>,
    database: Database,
    baseline: Baseline,
    pending: HashMap<Key, Pending>,
    snapshots: HashMap<String, Snapshot>,
}

/// The wire name of an event kind.
pub(super) fn event_name(event: NoteEvent) -> &'static str {
    match event {
        NoteEvent::Create => "create",
        NoteEvent::Modify => "modify",
        NoteEvent::Delete => "delete",
        NoteEvent::Rename => "rename",
    }
}

impl Dispatcher {
    /// Loads the baseline, so notes that already exist raise no events.
    pub(super) async fn new(core: Arc<Core>, database: Database) -> Result<Self> {
        let baseline = Baseline::load(&database).await?;
        let mut dispatcher = Self {
            core,
            database,
            baseline,
            pending: HashMap::new(),
            snapshots: HashMap::new(),
        };
        dispatcher.seed_snapshots().await;
        Ok(dispatcher)
    }

    async fn seed_snapshots(&mut self) {
        let active = self.core.active();
        let triggers = snapshot_triggers(&active);
        if triggers.is_empty() {
            return;
        }
        let paths: Vec<String> = self.baseline.paths().take(MAX_SNAPSHOTS).cloned().collect();
        for path in paths {
            if let Some(snapshot) = capture(&self.database, &triggers, &path).await {
                self.snapshots.insert(path, snapshot);
            }
        }
    }

    /// Classifies one committed change and queues the events it raises.
    pub(super) async fn handle(&mut self, change: &ChangeSet) {
        let changes = match self.baseline.apply(&self.database, change).await {
            Ok(changes) => changes,
            Err(_) => return,
        };
        self.core.mark_changed();
        self.enqueue(changes).await;
    }

    /// Diffs the whole index; used when change sets were missed.
    pub(super) async fn resync(&mut self) {
        if let Ok(changes) = self.baseline.resync(&self.database).await {
            self.core.mark_changed();
            self.enqueue(changes).await;
        }
    }

    async fn enqueue(&mut self, changes: Vec<Change>) {
        let active = self.core.active();
        let triggers = snapshot_triggers(&active);
        let now = self.core.clock.now_ms();
        for change in changes {
            let own_write = match (change.event, &change.hash) {
                (NoteEvent::Create | NoteEvent::Modify, Some(hash)) => {
                    self.core.own_writes.take(&change.path, hash)
                }
                _ => None,
            };
            let snapshot = match change.event {
                NoteEvent::Delete => self.snapshots.remove(&change.path),
                _ => None,
            };
            if let Some(old) = &change.old_path {
                self.snapshots.remove(old);
            }
            for item in active.iter() {
                for (index, trigger) in item.definition.on.iter().enumerate() {
                    let Trigger::Note(note) = trigger else {
                        continue;
                    };
                    if !matcher::event_allowed(note, change.event)
                        || !matcher::path_allowed(note, &change.path)
                    {
                        continue;
                    }
                    let window = note.debounce.map_or(DEFAULT_DEBOUNCE, |d| d.0);
                    let next = Pending {
                        event: change.event,
                        old_path: change.old_path.clone(),
                        due_ms: now + window.as_millis() as u64,
                        own_write: own_write.clone(),
                        snapshot: snapshot.clone(),
                    };
                    let key = (item.definition.name.clone(), index, change.path.clone());
                    match self.pending.remove(&key) {
                        Some(earlier) => {
                            if let Merged::Keep(merged) = earlier.merge(next) {
                                self.pending.insert(key, *merged);
                            }
                        }
                        None => {
                            self.pending.insert(key, next);
                        }
                    }
                }
            }
            if change.event != NoteEvent::Delete
                && !triggers.is_empty()
                && self.snapshots.len() < MAX_SNAPSHOTS
                && let Some(captured) = capture(&self.database, &triggers, &change.path).await
            {
                self.snapshots.insert(change.path.clone(), captured);
            }
        }
    }

    /// Starts runs for every queued event whose quiet period has passed.
    pub(super) async fn flush(&mut self) {
        let now = self.core.clock.now_ms();
        let due: Vec<Key> = self
            .pending
            .iter()
            .filter(|(_, pending)| pending.due_ms <= now)
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            if let Some(pending) = self.pending.remove(&key) {
                self.fire(&key, pending).await;
            }
        }
    }

    /// Runs until the change stream closes, which is the vault closing.
    pub(super) async fn run(mut self, mut changes: Receiver<ChangeSet>) {
        let mut tick = tokio::time::interval(FLUSH_EVERY);
        loop {
            tokio::select! {
                received = changes.recv() => match received {
                    Ok(change) => self.handle(&change).await,
                    Err(RecvError::Lagged(_)) => self.resync().await,
                    Err(RecvError::Closed) => return,
                },
                _ = tick.tick() => self.flush().await,
            }
        }
    }
}

/// How often an unopened database is checked for.
const DATABASE_POLL: Duration = Duration::from_millis(250);

/// Runs the dispatcher once the application database is open. The dispatcher
/// never opens the database itself, so it cannot outlive its runtime.
pub(super) async fn serve(core: Arc<Core>) {
    let database = loop {
        match core.vault.upgrade() {
            None => return,
            Some(vault) => {
                if let Some(database) = vault.existing_database() {
                    break database;
                }
            }
        }
        tokio::time::sleep(DATABASE_POLL).await;
    };
    let changes = database.subscribe_to_changes();
    if let Ok(dispatcher) = Dispatcher::new(core.clone(), database).await {
        core.dispatching
            .store(true, std::sync::atomic::Ordering::Release);
        dispatcher.run(changes).await;
    }
}
