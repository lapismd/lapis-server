use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A duration written as seconds (`30`) or with a unit (`500ms`, `45s`, `5m`, `2h`, `1d`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DurationSpec(pub Duration);

#[derive(Deserialize)]
#[serde(untagged)]
enum Raw {
    Seconds(u64),
    Text(String),
}

pub(super) fn parse(text: &str) -> Result<Duration, String> {
    let text = text.trim();
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, unit) = text.split_at(split);
    let value: u64 = digits
        .parse()
        .map_err(|_| format!("invalid duration `{text}`"))?;
    let overflow = || format!("duration `{text}` is too large");
    match unit.trim() {
        "ms" => Ok(Duration::from_millis(value)),
        "" | "s" => Ok(Duration::from_secs(value)),
        "m" => value
            .checked_mul(60)
            .map(Duration::from_secs)
            .ok_or_else(overflow),
        "h" => value
            .checked_mul(3600)
            .map(Duration::from_secs)
            .ok_or_else(overflow),
        "d" => value
            .checked_mul(86_400)
            .map(Duration::from_secs)
            .ok_or_else(overflow),
        other => Err(format!("unknown duration unit `{other}` in `{text}`")),
    }
}

impl DurationSpec {
    /// Parses the same syntax a definition accepts (`30`, `500ms`, `5m`, `1d`).
    pub fn parse_str(text: &str) -> Result<Duration, String> {
        parse(text)
    }
}

impl<'de> Deserialize<'de> for DurationSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let duration = match Raw::deserialize(deserializer)? {
            Raw::Seconds(seconds) => Duration::from_secs(seconds),
            Raw::Text(text) => parse(&text).map_err(serde::de::Error::custom)?,
        };
        Ok(Self(duration))
    }
}

impl Serialize for DurationSpec {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("{}ms", self.0.as_millis()))
    }
}
