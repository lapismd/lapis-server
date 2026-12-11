use std::fmt;

use super::validate::validate;
use super::{Definition, UsesValidators};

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

pub(super) fn invalid(message: impl Into<String>, line: Option<usize>) -> ParseError {
    ParseError {
        message: message.into(),
        line,
        column: None,
    }
}

/// Parses one workflow file and validates it.
pub fn parse_definition(source: &str) -> Result<Definition, ParseError> {
    parse_definition_with(source, &UsesValidators::default())
}

/// Like [`parse_definition`], accepting the `uses` kinds the host registered.
pub fn parse_definition_with(
    source: &str,
    validators: &UsesValidators,
) -> Result<Definition, ParseError> {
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
    validate(&definition, source, validators)?;
    Ok(definition)
}

pub(super) fn line_of(source: &str, needle: &str, occurrence: usize) -> Option<usize> {
    source
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(needle))
        .nth(occurrence)
        .map(|(index, _)| index + 1)
}
