//! Runs in flight and recently ended, so a sidecar change observed meanwhile
//! is attributed to them (SRV-WFL-032).
use std::sync::Mutex;
use std::time::{Duration, Instant};

use lapis_workflow_core::run::OwnWrite;

/// Windows kept, newest last.
const MAX_WINDOWS: usize = 256;
/// Observer settle: two identical reads, plus one more poll of margin.
const GRACE_POLLS: u32 = 3;

struct Window {
    write: OwnWrite,
    started: Instant,
    ended: Option<Instant>,
}

/// Runs that may write files, from start until their grace period passes.
pub(super) struct RunWindows {
    grace: Duration,
    entries: Mutex<Vec<Window>>,
}

impl RunWindows {
    pub(super) fn new(poll: Duration) -> Self {
        Self {
            grace: poll * GRACE_POLLS,
            entries: Mutex::default(),
        }
    }

    pub(super) fn open(&self, write: OwnWrite) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        self.prune(&mut entries);
        entries.push(Window {
            write,
            started: Instant::now(),
            ended: None,
        });
    }

    pub(super) fn close(&self, run_id: &str) {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(window) = entries.iter_mut().find(|w| w.write.run_id == run_id) {
            window.ended = Some(Instant::now());
        }
    }

    /// Runs that were in flight, or had ended less than the grace period
    /// earlier, when a change was first seen.
    pub(super) fn overlapping(&self, seen: Instant) -> Vec<OwnWrite> {
        let entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries
            .iter()
            .filter(|w| w.started <= seen && w.ended.is_none_or(|end| seen <= end + self.grace))
            .map(|w| w.write.clone())
            .collect()
    }

    fn prune(&self, entries: &mut Vec<Window>) {
        let keep = self.grace * 4;
        entries.retain(|w| w.ended.is_none_or(|end| end.elapsed() <= keep));
        if entries.len() >= MAX_WINDOWS {
            entries.remove(0);
        }
    }
}

/// Picks the write a workflow is judged against: its own run first, then an
/// exact content match, then the deepest other run. Overlapping runs of one
/// workflow resolve to the deepest, so a chain never resets its depth.
pub(super) fn attribute(
    workflow: &str,
    exact: Option<&OwnWrite>,
    windows: &[OwnWrite],
) -> Option<OwnWrite> {
    let deepest = |own: bool| {
        windows
            .iter()
            .filter(|w| (w.workflow == workflow) == own)
            .max_by_key(|w| w.chain_depth)
    };
    deepest(true).or(exact).or_else(|| deepest(false)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(run: &str, workflow: &str, depth: u32) -> OwnWrite {
        OwnWrite {
            run_id: run.into(),
            workflow: workflow.into(),
            chain_depth: depth,
        }
    }

    #[test]
    fn a_window_covers_the_run_and_its_grace_then_is_forgotten() {
        let windows = RunWindows::new(Duration::from_millis(20));
        windows.open(write("r1", "w", 0));
        assert_eq!(windows.overlapping(Instant::now()).len(), 1);
        windows.close("r1");
        assert_eq!(windows.overlapping(Instant::now()).len(), 1, "grace");
        std::thread::sleep(Duration::from_millis(300));
        assert!(windows.overlapping(Instant::now()).is_empty());
        windows.open(write("r2", "w", 0));
        assert_eq!(windows.entries.lock().unwrap().len(), 1, "pruned");
    }

    #[test]
    fn a_change_seen_before_the_run_started_is_not_attributed() {
        let before = Instant::now();
        let windows = RunWindows::new(Duration::from_millis(20));
        std::thread::sleep(Duration::from_millis(5));
        windows.open(write("r1", "w", 0));
        assert!(windows.overlapping(before).is_empty());
    }

    #[test]
    fn the_workflows_own_deepest_run_wins_over_other_runs_and_exact_matches() {
        let windows = [write("a", "w", 1), write("b", "w", 3), write("c", "x", 7)];
        let exact = write("e", "y", 5);
        assert_eq!(attribute("w", Some(&exact), &windows).unwrap().run_id, "b");
        assert_eq!(attribute("z", Some(&exact), &windows).unwrap().run_id, "e");
        assert_eq!(attribute("z", None, &windows).unwrap().run_id, "c");
        assert!(attribute("z", None, &[]).is_none());
    }
}
