//! `${{ expression }}` templating (SRV-WFL-015).
//!
//! Templates expand with the same bounded evaluator as conditions. Text that
//! reaches a shell is quoted per substituted value, so event data can never
//! become command syntax.

use serde_json::Value;

use crate::expr::{Budget, ErrorKind, Expr, ExprError, Limits, Scope, display};

const OPEN: &str = "${{";

/// How substituted values are written into the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quote {
    /// Values are inserted as text.
    Plain,
    /// Every value is POSIX single-quoted.
    Shell,
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Text(String),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    parts: Vec<Part>,
}

/// Wraps text in single quotes, escaping each embedded quote as `'\''`.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Index of the `}}` that closes an expression, ignoring any inside a string.
fn close_of(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut quote, mut index) = (None, 0);
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(_) if byte == b'\\' => index += 1,
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'\'' || byte == b'"' => quote = Some(byte),
            None if text[index..].starts_with("}}") => return Some(index),
            None => {}
        }
        index += 1;
    }
    None
}

impl Template {
    pub fn parse(text: &str) -> Result<Self, ExprError> {
        let (mut parts, mut rest) = (Vec::new(), text);
        while let Some(start) = rest.find(OPEN) {
            if start > 0 {
                parts.push(Part::Text(rest[..start].to_string()));
            }
            let inner = &rest[start + OPEN.len()..];
            let Some(end) = close_of(inner) else {
                return Err(ExprError::new(ErrorKind::Syntax, "unterminated `${{`"));
            };
            parts.push(Part::Expr(Expr::parse(inner[..end].trim())?));
            rest = &inner[end + 2..];
        }
        if !rest.is_empty() {
            parts.push(Part::Text(rest.to_string()));
        }
        Ok(Self { parts })
    }

    /// Renders to text, quoting each substituted value when asked.
    pub fn render(
        &self,
        scope: &Scope,
        limits: &Limits,
        quote: Quote,
    ) -> Result<String, ExprError> {
        let mut out = String::new();
        for part in &self.parts {
            match part {
                Part::Text(text) => out.push_str(text),
                Part::Expr(expr) => {
                    let value = expr.eval(scope, &mut Budget::new(limits))?;
                    let text = display(&value);
                    match quote {
                        Quote::Plain => out.push_str(&text),
                        Quote::Shell => out.push_str(&shell_quote(&text)),
                    }
                }
            }
        }
        Ok(out)
    }

    /// A template that is exactly one expression keeps the value's type.
    fn render_typed(&self, scope: &Scope, limits: &Limits) -> Result<Value, ExprError> {
        match self.parts.as_slice() {
            [Part::Expr(expr)] => expr.eval(scope, &mut Budget::new(limits)),
            _ => self.render(scope, limits, Quote::Plain).map(Value::String),
        }
    }
}

/// Checks every template in `value` without rendering it.
pub fn validate_json(value: &Value) -> Result<(), ExprError> {
    match value {
        Value::String(text) => Template::parse(text).map(|_| ()),
        Value::Array(items) => items.iter().try_for_each(validate_json),
        Value::Object(map) => map.values().try_for_each(validate_json),
        _ => Ok(()),
    }
}

/// Expands templates in every string, recursively through maps and lists.
pub fn render_json(value: &Value, scope: &Scope, limits: &Limits) -> Result<Value, ExprError> {
    match value {
        Value::String(text) if text.contains(OPEN) => {
            Template::parse(text)?.render_typed(scope, limits)
        }
        Value::Array(items) => items
            .iter()
            .map(|item| render_json(item, scope, limits))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(map) => map
            .iter()
            .map(|(key, item)| Ok((key.clone(), render_json(item, scope, limits)?)))
            .collect::<Result<serde_json::Map<_, _>, ExprError>>()
            .map(Value::Object),
        other => Ok(other.clone()),
    }
}
