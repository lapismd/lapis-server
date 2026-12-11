use chrono::{TimeZone, Utc};
use chrono_tz::Tz;
use lapis_workflow_core::definition::{ScheduleTrigger, parse_definition};
use lapis_workflow_core::schedule::{Cron, Next, next_fire};

fn ms(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
        .unwrap()
        .timestamp_millis()
}

fn cron(text: &str, after: i64, zone: &str) -> Option<i64> {
    Cron::parse(text)
        .unwrap()
        .next_after(after, zone.parse().unwrap())
}

#[test]
fn fields_lists_ranges_steps_and_names_parse() {
    assert_eq!(
        cron("*/15 * * * *", ms(2026, 3, 1, 10, 0), "UTC"),
        Some(ms(2026, 3, 1, 10, 15))
    );
    assert_eq!(
        cron("0 9-17/4 * * mon,fri", ms(2026, 3, 1, 10, 0), "UTC"),
        Some(ms(2026, 3, 2, 9, 0))
    );
    assert_eq!(
        cron("30 8 1 jan *", ms(2026, 3, 1, 0, 0), "UTC"),
        Some(ms(2027, 1, 1, 8, 30))
    );
    assert_eq!(
        cron("0 0 * * 7", ms(2026, 3, 1, 10, 0), "UTC"),
        Some(ms(2026, 3, 8, 0, 0))
    );
}

#[test]
fn day_of_month_and_weekday_are_alternatives_when_both_are_restricted() {
    // 2026-03-13 is a Friday; day 15 is a Sunday.
    assert_eq!(
        cron("0 0 15 * fri", ms(2026, 3, 1, 0, 0), "UTC"),
        Some(ms(2026, 3, 6, 0, 0))
    );
}

#[test]
fn the_result_is_strictly_after_the_instant_given() {
    let at = ms(2026, 3, 1, 10, 0);
    assert_eq!(cron("0 10 * * *", at, "UTC"), Some(ms(2026, 3, 2, 10, 0)));
    assert_eq!(cron("* * * * *", at, "UTC"), Some(at + 60_000));
}

#[test]
fn the_timezone_decides_the_wall_clock() {
    let after = ms(2026, 7, 1, 0, 0);
    assert_eq!(
        cron("0 9 * * *", after, "America/New_York"),
        Some(ms(2026, 7, 1, 13, 0))
    );
    assert_eq!(
        cron("0 9 * * *", after, "Asia/Tokyo"),
        Some(ms(2026, 7, 2, 0, 0))
    );
}

#[test]
fn a_time_inside_a_spring_gap_is_skipped_and_an_autumn_repeat_fires_once() {
    // 02:30 does not exist on 2026-03-08 in New York.
    let gap = cron("30 2 * * *", ms(2026, 3, 8, 0, 0), "America/New_York");
    assert_eq!(gap, Some(ms(2026, 3, 9, 6, 30)));
    // 01:30 happens twice on 2026-11-01; the first (EDT, UTC-4) wins.
    let repeat = cron("30 1 * * *", ms(2026, 11, 1, 0, 0), "America/New_York");
    assert_eq!(repeat, Some(ms(2026, 11, 1, 5, 30)));
}

#[test]
fn syntax_errors_name_the_field() {
    for (text, needle) in [
        ("* * * *", "five fields"),
        ("61 * * * *", "minute"),
        ("* 24 * * *", "hour"),
        ("* * 0 * *", "day of month"),
        ("* * * 13 *", "month"),
        ("* * * * 8", "day of week"),
        ("5-1 * * * *", "reversed"),
        ("*/0 * * * *", "step"),
        ("* * * foo *", "month"),
    ] {
        let error = Cron::parse(text).unwrap_err().to_string();
        assert!(error.contains(needle), "{text}: {error}");
    }
}

#[test]
fn an_unsatisfiable_expression_never_fires() {
    assert_eq!(cron("0 0 31 feb *", ms(2026, 1, 1, 0, 0), "UTC"), None);
}

fn schedule(yaml: &str) -> ScheduleTrigger {
    ScheduleTrigger {
        cron: yaml.strip_prefix("cron:").map(str::to_string),
        every: yaml.strip_prefix("every:").map(|text| {
            lapis_workflow_core::definition::DurationSpec(
                lapis_workflow_core::definition::DurationSpec::parse_str(text).unwrap(),
            )
        }),
        timezone: None,
    }
}

#[test]
fn every_counts_whole_intervals_from_the_last_fire_and_skips_missed_ones() {
    let trigger = schedule("every:1h");
    let hour = 3_600_000;
    let utc: Tz = "UTC".parse().unwrap();
    assert_eq!(
        next_fire(&trigger, None, 5_000, utc),
        Next::At(5_000 + hour)
    );
    assert_eq!(next_fire(&trigger, Some(0), 10, utc), Next::At(hour));
    // Stopped for three and a half hours: the next fire is the next boundary, not a catch-up.
    assert_eq!(
        next_fire(&trigger, Some(0), 3 * hour + hour / 2, utc),
        Next::At(4 * hour)
    );
    // A clock that moved backwards never schedules the past.
    assert_eq!(
        next_fire(&trigger, Some(10 * hour), hour, utc),
        Next::At(11 * hour)
    );
}

#[test]
fn cron_uses_the_trigger_zone_or_the_default() {
    let mut trigger = schedule("cron:0 9 * * *");
    let utc: Tz = "UTC".parse().unwrap();
    let after = ms(2026, 7, 1, 0, 0);
    assert_eq!(
        next_fire(&trigger, None, after, utc),
        Next::At(ms(2026, 7, 1, 9, 0))
    );
    trigger.timezone = Some("America/New_York".into());
    assert_eq!(
        next_fire(&trigger, None, after, utc),
        Next::At(ms(2026, 7, 1, 13, 0))
    );
    let never = ScheduleTrigger {
        cron: Some("0 0 31 feb *".into()),
        every: None,
        timezone: None,
    };
    assert_eq!(next_fire(&never, None, after, utc), Next::Never);
}

#[test]
fn a_definition_with_a_bad_cron_expression_is_rejected_at_parse_time() {
    let yaml = "name: w\non:\n  - schedule:\n      cron: \"61 * * * *\"\nactions:\n  - id: a\n    run: echo hi\n";
    let error = parse_definition(yaml).unwrap_err().to_string();
    assert!(error.contains("minute"), "{error}");
    let ok = yaml.replace("61", "5");
    assert!(parse_definition(&ok).is_ok());
}
