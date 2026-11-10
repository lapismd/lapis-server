use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Evidence, EvidenceData, Run, RunId, RunStatus, TriggerEvent};

/// Time source, injectable so tests are deterministic.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64)
    }
}

/// Run and evidence storage. A durable implementation replaces the memory one
/// without changing the engine.
pub trait RunStore: Send + Sync {
    fn create_run(&self, workflow: &str, fingerprint: &str, trigger: TriggerEvent) -> Run;
    /// Terminal states are final: a later change is ignored and `false` returned.
    fn set_status(&self, id: &str, status: RunStatus) -> bool;
    /// Appends evidence and returns its sequence; unknown runs return `None`.
    fn append(&self, id: &str, data: EvidenceData) -> Option<u64>;
    /// Evidence with a sequence greater than `after`, in order, at most `limit`.
    fn evidence_after(&self, id: &str, after: u64, limit: usize) -> Vec<Evidence>;
    fn get(&self, id: &str) -> Option<Run>;
    fn list(&self) -> Vec<Run>;
    /// Drops the oldest finished runs until at most `keep` remain. Runs that are
    /// not terminal are never dropped. Returns how many were removed.
    fn prune(&self, keep: usize) -> usize;
}

#[derive(Default)]
struct Inner {
    order: Vec<RunId>,
    runs: HashMap<RunId, Run>,
    evidence: HashMap<RunId, Vec<Evidence>>,
}

pub struct MemoryRunStore {
    clock: Arc<dyn Clock>,
    inner: Mutex<Inner>,
}

impl MemoryRunStore {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            inner: Mutex::default(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Default for MemoryRunStore {
    fn default() -> Self {
        Self::new(Arc::new(SystemClock))
    }
}

impl RunStore for MemoryRunStore {
    fn create_run(&self, workflow: &str, fingerprint: &str, trigger: TriggerEvent) -> Run {
        let run = Run {
            id: uuid::Uuid::new_v4().to_string(),
            workflow: workflow.to_string(),
            fingerprint: fingerprint.to_string(),
            trigger,
            status: RunStatus::Pending,
            created_ms: self.clock.now_ms(),
            finished_ms: None,
        };
        let mut inner = self.lock();
        inner.order.push(run.id.clone());
        inner.runs.insert(run.id.clone(), run.clone());
        run
    }

    fn set_status(&self, id: &str, status: RunStatus) -> bool {
        let now = self.clock.now_ms();
        let mut inner = self.lock();
        let Some(run) = inner.runs.get_mut(id) else {
            return false;
        };
        if run.status.is_terminal() {
            return false;
        }
        run.status = status;
        if status.is_terminal() {
            run.finished_ms = Some(now);
        }
        true
    }

    fn append(&self, id: &str, data: EvidenceData) -> Option<u64> {
        let at_ms = self.clock.now_ms();
        let mut inner = self.lock();
        if !inner.runs.contains_key(id) {
            return None;
        }
        let rows = inner.evidence.entry(id.to_string()).or_default();
        let sequence = rows.len() as u64 + 1;
        rows.push(Evidence {
            run: id.to_string(),
            sequence,
            at_ms,
            data,
        });
        Some(sequence)
    }

    fn evidence_after(&self, id: &str, after: u64, limit: usize) -> Vec<Evidence> {
        let inner = self.lock();
        inner.evidence.get(id).map_or_else(Vec::new, |rows| {
            rows.iter()
                .filter(|row| row.sequence > after)
                .take(limit)
                .cloned()
                .collect()
        })
    }

    fn get(&self, id: &str) -> Option<Run> {
        self.lock().runs.get(id).cloned()
    }

    fn list(&self) -> Vec<Run> {
        let inner = self.lock();
        inner
            .order
            .iter()
            .filter_map(|id| inner.runs.get(id).cloned())
            .collect()
    }

    fn prune(&self, keep: usize) -> usize {
        let mut inner = self.lock();
        let mut excess = inner.order.len().saturating_sub(keep);
        let mut removed = Vec::new();
        for id in &inner.order {
            if excess == 0 {
                break;
            }
            if inner
                .runs
                .get(id)
                .is_some_and(|run| run.status.is_terminal())
            {
                removed.push(id.clone());
                excess -= 1;
            }
        }
        inner.order.retain(|id| !removed.contains(id));
        for id in &removed {
            inner.runs.remove(id);
            inner.evidence.remove(id);
        }
        removed.len()
    }
}
