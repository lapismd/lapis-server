//! Per workflow and trigger start budget, a backstop for loops that
//! attribution cannot see (SRV-WFL-033).
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Plugin-triggered starts a workflow may make per trigger in one window.
pub(super) const LIMIT: usize = 20;
pub(super) const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Budget {
    starts: VecDeque<Instant>,
    reported: bool,
}

pub(super) enum Admission {
    Run,
    /// Refused; the first refusal of a window is the one to record.
    Refused {
        first: bool,
    },
}

pub(super) struct PluginRate {
    limit: usize,
    window: Duration,
    budgets: Mutex<HashMap<(String, String), Budget>>,
}

impl PluginRate {
    pub(super) fn new() -> Self {
        Self::with(LIMIT, WINDOW)
    }

    fn with(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window,
            budgets: Mutex::default(),
        }
    }

    pub(super) fn limit(&self) -> usize {
        self.limit
    }

    pub(super) fn window(&self) -> Duration {
        self.window
    }

    pub(super) fn admit(&self, workflow: &str, trigger: &str) -> Admission {
        let now = Instant::now();
        let mut budgets = self.budgets.lock().unwrap_or_else(|e| e.into_inner());
        let budget = budgets
            .entry((workflow.to_string(), trigger.to_string()))
            .or_default();
        while budget
            .starts
            .front()
            .is_some_and(|at| now.duration_since(*at) > self.window)
        {
            budget.starts.pop_front();
        }
        if budget.starts.len() >= self.limit {
            let first = !budget.reported;
            budget.reported = true;
            return Admission::Refused { first };
        }
        budget.reported = false;
        budget.starts.push_back(now);
        Admission::Run
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_past_the_limit_and_reports_once_per_window() {
        let rate = PluginRate::with(2, Duration::from_millis(50));
        assert!(matches!(rate.admit("w", "t"), Admission::Run));
        assert!(matches!(rate.admit("w", "t"), Admission::Run));
        assert!(matches!(
            rate.admit("w", "t"),
            Admission::Refused { first: true }
        ));
        assert!(matches!(
            rate.admit("w", "t"),
            Admission::Refused { first: false }
        ));
        assert!(matches!(rate.admit("w", "other"), Admission::Run));
        std::thread::sleep(Duration::from_millis(60));
        assert!(matches!(rate.admit("w", "t"), Admission::Run));
    }
}
