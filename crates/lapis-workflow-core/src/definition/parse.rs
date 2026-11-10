use std::collections::BTreeSet;
use std::fmt;

use super::{Definition, QueryKind, QueryMode, QueryTrigger, Trigger};

/// A rejected definition with the position serde or validation found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.line, self.column) {
            (Some(line), Some(column)) => {
                write!(f, "{} (line {line}, column {column})", self.message)
            }
            (Some(line), None) => write!(f, "{} (line {line})", self.message),
            _ => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ParseError {}

fn invalid(message: impl Into<String>, line: Option<usize>) -> ParseError {
    ParseError {
        message: message.into(),
        line,
        column: None,
    }
}

/// Parses one workflow file and validates it.
pub fn parse_definition(source: &str) -> Result<Definition, ParseError> {
    let definition: Definition = serde_yaml::from_str(source).map_err(|error| {
        let location = error.location();
        // serde_yaml appends " at line N column M"; the position is kept in fields.
        let text = error.to_string();
        let message = match text.rfind(" at line ") {
            Some(index) => text[..index].to_string(),
            None => text,
        };
        ParseError {
            message,
            line: location.as_ref().map(|l| l.line()),
            column: location.as_ref().map(|l| l.column()),
        }
    })?;
    validate(&definition, source)?;
    Ok(definition)
}

fn line_of(source: &str, needle: &str, occurrence: usize) -> Option<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(needle))
        .nth(occurrence)
        .map(|(index, _)| index + 1)
}

/// A Bases query needs a filter; an older query names a view or query text.
fn validate_query(query: &QueryTrigger) -> Result<(), String> {
    if query.kind == QueryKind::Bases {
        let Some(filters) = &query.filters else {
            return Err("a `bases` query needs `filters`".into());
        };
        if !is_filter_group(filters) {
            return Err("`filters` must be an `and`, `or` or `not` group".into());
        }
    } else if query.filters.is_some() {
        return Err("`filters` belongs to a `bases` query".into());
    }
    if query.mode == QueryMode::Threshold && query.threshold.is_none() {
        return Err("a `threshold` query needs `threshold`".into());
    }
    Ok(())
}

fn is_filter_group(value: &serde_json::Value) -> bool {
    let Some(map) = value.as_object() else {
        return false;
    };
    map.len() == 1
        && ["and", "or", "not"]
            .iter()
            .any(|key| map.get(*key).is_some_and(serde_json::Value::is_array))
}

fn validate(definition: &Definition, source: &str) -> Result<(), ParseError> {
    if definition.name.trim().is_empty() {
        return Err(invalid(
            "`name` must not be empty",
            line_of(source, "name:", 0),
        ));
    }
    if definition.on.is_empty() {
        return Err(invalid(
            "`on` must list at least one trigger",
            line_of(source, "on:", 0),
        ));
    }
    if definition.actions.is_empty() {
        return Err(invalid(
            "`actions` must list at least one action",
            line_of(source, "actions:", 0),
        ));
    }
    for trigger in &definition.on {
        if let Trigger::Schedule(schedule) = trigger
            && schedule.cron.is_some() == schedule.every.is_some()
        {
            return Err(invalid(
                "a `schedule` trigger needs exactly one of `cron` or `every`",
                line_of(source, "schedule", 0),
            ));
        }
    }
    for trigger in &definition.on {
        if let Trigger::Query(query) = trigger
            && let Err(message) = validate_query(query)
        {
            return Err(invalid(message, line_of(source, "query", 0)));
        }
    }
    let mut seen = BTreeSet::new();
    for action in &definition.actions {
        let needle = format!("id: {}", action.id);
        if action.id.trim().is_empty() {
            return Err(invalid(
                "an action `id` must not be empty",
                line_of(source, "id:", 0),
            ));
        }
        if !seen.insert(action.id.as_str()) {
            return Err(invalid(
                format!("duplicate action id `{}`", action.id),
                line_of(source, &needle, 1),
            ));
        }
        if action.run.is_some() == action.uses.is_some() {
            return Err(invalid(
                format!(
                    "action `{}` needs exactly one of `run` or `uses`",
                    action.id
                ),
                line_of(source, &needle, 0),
            ));
        }
    }
    Ok(())
}
