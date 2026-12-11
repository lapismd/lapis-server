//! Five-field cron expressions (SRV-WFL-024).
//!
//! Fields are minute, hour, day of month, month and day of week. Each field
//! accepts `*`, lists, ranges, `/step` and, for month and weekday, three
//! letter English names. When both day fields are restricted a day matches if
//! either does, as in Vixie cron.

use chrono::{DateTime, Datelike, Duration, LocalResult, NaiveDate, TimeZone, Timelike, Utc};
use chrono_tz::Tz;

/// Days searched before an expression is declared unsatisfiable.
const SEARCH_DAYS: i64 = 366 * 8;

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const WEEKDAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// A syntax error naming the field and what was wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronError(pub String);

impl std::fmt::Display for CronError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid cron expression: {}", self.0)
    }
}

impl std::error::Error for CronError {}

/// A parsed expression stored as one bit set per field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    minutes: u64,
    hours: u64,
    days: u64,
    months: u64,
    weekdays: u64,
    any_day: bool,
    any_weekday: bool,
}

struct Field<'a> {
    name: &'a str,
    min: u32,
    max: u32,
    names: &'a [&'a str],
    /// Number the first name stands for.
    name_base: u32,
}

fn number(field: &Field<'_>, text: &str) -> Result<u32, CronError> {
    let lower = text.to_ascii_lowercase();
    if let Some(index) = field.names.iter().position(|name| *name == lower) {
        return Ok(index as u32 + field.name_base);
    }
    text.parse::<u32>()
        .ok()
        .filter(|value| (field.min..=field.max).contains(value))
        .ok_or_else(|| CronError(format!("{} `{text}` is out of range", field.name)))
}

fn bits(field: &Field<'_>, text: &str) -> Result<(u64, bool), CronError> {
    let mut set = 0u64;
    let mut star = false;
    for part in text.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => {
                let step: u32 =
                    step.parse().ok().filter(|step| *step > 0).ok_or_else(|| {
                        CronError(format!("{} step `{step}` is invalid", field.name))
                    })?;
                (range, step)
            }
            None => (part, 1),
        };
        let (low, high) = if range == "*" {
            star |= step == 1;
            (field.min, field.max)
        } else if let Some((low, high)) = range.split_once('-') {
            (number(field, low)?, number(field, high)?)
        } else {
            let low = number(field, range)?;
            (low, if part.contains('/') { field.max } else { low })
        };
        if low > high {
            return Err(CronError(format!(
                "{} range `{range}` is reversed",
                field.name
            )));
        }
        let mut value = low;
        while value <= high {
            set |= 1 << value;
            value += step;
        }
    }
    Ok((set, star))
}

impl Cron {
    pub fn parse(text: &str) -> Result<Self, CronError> {
        let parts: Vec<&str> = text.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = parts[..] else {
            return Err(CronError(format!(
                "expected five fields, found {}",
                parts.len()
            )));
        };
        let field = |name, min, max, names, name_base| Field {
            name,
            min,
            max,
            names,
            name_base,
        };
        let (minutes, _) = bits(&field("minute", 0, 59, &[], 0), minute)?;
        let (hours, _) = bits(&field("hour", 0, 23, &[], 0), hour)?;
        let (days, any_day) = bits(&field("day of month", 1, 31, &[], 0), day)?;
        let (months, _) = bits(&field("month", 1, 12, &MONTHS, 1), month)?;
        let (mut weekdays, any_weekday) = bits(&field("day of week", 0, 7, &WEEKDAYS, 0), weekday)?;
        if weekdays & (1 << 7) != 0 {
            weekdays = (weekdays & !(1 << 7)) | 1;
        }
        Ok(Self {
            minutes,
            hours,
            days,
            months,
            weekdays,
            any_day,
            any_weekday,
        })
    }

    fn day_matches(&self, date: NaiveDate) -> bool {
        if self.months & (1 << date.month()) == 0 {
            return false;
        }
        let day = self.days & (1 << date.day()) != 0;
        let weekday = self.weekdays & (1 << date.weekday().num_days_from_sunday()) != 0;
        match (self.any_day, self.any_weekday) {
            (false, false) => day || weekday,
            (false, true) => day,
            (true, false) => weekday,
            (true, true) => true,
        }
    }

    /// The first occurrence strictly after `after_ms` (UTC milliseconds),
    /// evaluated in `zone`. A time inside a spring-forward gap is skipped and
    /// a repeated autumn time fires at its first occurrence.
    pub fn next_after(&self, after_ms: i64, zone: Tz) -> Option<i64> {
        let after = DateTime::from_timestamp_millis(after_ms)?.with_timezone(&zone);
        let start = after.naive_local().with_second(0)?.with_nanosecond(0)? + Duration::minutes(1);
        for offset in 0..SEARCH_DAYS {
            let date = start.date().checked_add_signed(Duration::days(offset))?;
            if !self.day_matches(date) {
                continue;
            }
            for hour in (0..24).filter(|h| self.hours & (1 << h) != 0) {
                for minute in (0..60).filter(|m| self.minutes & (1 << m) != 0) {
                    let local = date.and_hms_opt(hour, minute, 0)?;
                    if local < start {
                        continue;
                    }
                    let utc: DateTime<Utc> = match zone.from_local_datetime(&local) {
                        LocalResult::Single(value) => value.with_timezone(&Utc),
                        LocalResult::Ambiguous(first, _) => first.with_timezone(&Utc),
                        LocalResult::None => continue,
                    };
                    if utc.timestamp_millis() > after_ms {
                        return Some(utc.timestamp_millis());
                    }
                }
            }
        }
        None
    }
}
