use chrono::{DateTime, NaiveDate};
use serde_json::Value;

use super::{CriteriaError, error};

/// A bound SQL parameter value.
#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    Text(String),
    Integer(i64),
    Real(f64),
}

/// A filter value classified for the column it is compared with.
pub(super) enum Operand {
    Text(String),
    Number(f64),
    Boolean(bool),
    /// `YYYY-MM-DD` or a longer ISO date-time string.
    Date(String),
}

pub(super) fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 10
        && NaiveDate::parse_from_str(&text[..10], "%Y-%m-%d").is_ok()
        && (bytes.len() == 10 || bytes[10] == b'T')
}

pub(super) fn operand(value: &Value) -> Result<Operand, CriteriaError> {
    match value {
        Value::String(text) if is_date(text) => Ok(Operand::Date(text.clone())),
        Value::String(text) => Ok(Operand::Text(text.clone())),
        Value::Number(number) => number
            .as_f64()
            .map(Operand::Number)
            .map_or_else(|| error("a filter number is out of range"), Ok),
        Value::Bool(flag) => Ok(Operand::Boolean(*flag)),
        _ => error("a filter value must be a string, number or boolean"),
    }
}

/// Epoch milliseconds for a number or an ISO date, for `file.ctime`/`file.mtime`.
pub(super) fn instant(value: &Value) -> Result<f64, CriteriaError> {
    match value {
        Value::Number(number) => number
            .as_f64()
            .map_or_else(|| error("a filter number is out of range"), Ok),
        Value::String(text) => {
            if let Ok(time) = DateTime::parse_from_rfc3339(text) {
                return Ok(time.timestamp_millis() as f64);
            }
            NaiveDate::parse_from_str(text.get(..10).unwrap_or(text), "%Y-%m-%d")
                .ok()
                .and_then(|date| date.and_hms_opt(0, 0, 0))
                .map(|time| time.and_utc().timestamp_millis() as f64)
                .map_or_else(|| error(format!("`{text}` is not a date or timestamp")), Ok)
        }
        _ => error("a time filter needs a number of milliseconds or an ISO date"),
    }
}

/// Escapes `LIKE` wildcards for use with `ESCAPE '\'`.
pub(super) fn like_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
