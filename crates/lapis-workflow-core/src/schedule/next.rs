use chrono_tz::Tz;

use super::Cron;
use crate::definition::ScheduleTrigger;

/// When a schedule fires next, relative to what was persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Fire at this UTC millisecond instant.
    At(i64),
    /// The schedule can never fire again.
    Never,
}

fn zone(trigger: &ScheduleTrigger, default: Tz) -> Tz {
    trigger
        .timezone
        .as_deref()
        .and_then(|name| name.parse().ok())
        .unwrap_or(default)
}

/// The next fire strictly after `now_ms`, skipping every occurrence missed
/// while the host was stopped. `every` counts from `last_fired_ms` in whole
/// intervals; `cron` evaluates in the trigger's zone or `default_zone`.
pub fn next_fire(
    trigger: &ScheduleTrigger,
    last_fired_ms: Option<i64>,
    now_ms: i64,
    default_zone: Tz,
) -> Next {
    if let Some(every) = trigger.every {
        let width = i64::try_from(every.0.as_millis())
            .unwrap_or(i64::MAX)
            .max(1);
        let Some(last) = last_fired_ms else {
            return Next::At(now_ms.saturating_add(width));
        };
        let intervals = (now_ms.saturating_sub(last).div_euclid(width) + 1).max(1);
        return Next::At(last.saturating_add(intervals.saturating_mul(width)));
    }
    let next = trigger
        .cron
        .as_deref()
        .and_then(|text| Cron::parse(text).ok())
        .and_then(|cron| cron.next_after(now_ms, zone(trigger, default_zone)));
    next.map_or(Next::Never, Next::At)
}
