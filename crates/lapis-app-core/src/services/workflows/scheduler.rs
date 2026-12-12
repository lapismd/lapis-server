//! Schedule triggers (SRV-WFL-024).
//!
//! `every` and five-field `cron` triggers fire from a one-second tick. The
//! last fire time is persisted before the run starts, so a restart neither
//! replays nor duplicates a fire, and occurrences missed while stopped are
//! skipped rather than caught up.
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use lapis_workflow_core::definition::{Definition, ScheduleTrigger, Trigger};
use lapis_workflow_core::run::TriggerEvent;
use lapis_workflow_core::schedule::{Next, next_fire};
use serde_json::json;

use super::core::Core;
use super::state::trigger_key;

/// How often the scheduler looks for due triggers.
const TICK: Duration = Duration::from_secs(1);

pub(super) struct Scheduler {
    pub(super) core: Arc<Core>,
    /// Next fire time of each schedule trigger, in UTC milliseconds.
    next: HashMap<String, i64>,
    /// Next evaluation of each query trigger.
    pub(super) query_next: HashMap<String, i64>,
}

impl Scheduler {
    pub(super) fn new(core: Arc<Core>) -> Self {
        Self {
            core,
            next: HashMap::new(),
            query_next: HashMap::new(),
        }
    }

    /// Fires everything due now.
    pub(super) async fn tick(&mut self) {
        let now = self.core.clock.now_ms() as i64;
        let changed = self.core.take_changed();
        let active = self.core.active();
        for item in active.iter() {
            for (index, trigger) in item.definition.on.iter().enumerate() {
                match trigger {
                    Trigger::Schedule(schedule) => {
                        self.schedule(&item.definition, index, schedule, now)
                    }
                    Trigger::Query(query) => {
                        self.query(&item.definition, index, query, now, changed)
                            .await;
                    }
                    _ => {}
                }
            }
        }
    }

    fn schedule(
        &mut self,
        definition: &Definition,
        index: usize,
        trigger: &ScheduleTrigger,
        now: i64,
    ) {
        let key = trigger_key(&definition.name, index, trigger);
        let core = &self.core;
        let due = match self.next.get(&key) {
            Some(due) => *due,
            None => {
                let last = core.triggers().last_fired(&key);
                if trigger.every.is_some()
                    && last.is_none()
                    && core.triggers().set_last_fired(&key, now).is_err()
                {
                    return;
                }
                if let Next::At(at) = next_fire(trigger, last, now, core.zone) {
                    self.next.insert(key, at);
                }
                return;
            }
        };
        if now < due {
            return;
        }
        // Persist first: a crash after this point skips a fire rather than repeating it.
        if core.triggers().set_last_fired(&key, due).is_err() {
            return;
        }
        let next = next_fire(trigger, Some(due), now, core.zone);
        match next {
            Next::At(at) => self.next.insert(key, at),
            Next::Never => self.next.remove(&key),
        };
        let payload = json!({
            "scheduled_at_ms": due,
            "cron": trigger.cron,
            "every_ms": trigger.every.map(|every| every.0.as_millis() as u64),
            "timezone": trigger.timezone.clone().unwrap_or_else(|| self.core.zone.to_string()),
        });
        let event = TriggerEvent::with_payload("schedule", payload).unwrap_or(TriggerEvent {
            kind: "schedule".into(),
            payload: serde_json::Value::Null,
        });
        self.core.start_triggered(definition, event);
    }
}

/// Ticks until the task is aborted at vault close.
pub(super) async fn serve(core: Arc<Core>) {
    let mut scheduler = Scheduler::new(core);
    let mut interval = tokio::time::interval(TICK);
    loop {
        interval.tick().await;
        scheduler.tick().await;
    }
}
