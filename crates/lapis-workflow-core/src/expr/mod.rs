//! Purpose-built condition and template expressions (SRV-WFL-014).
//!
//! The language reads three JSON values (`event`, `vault`, `run`) and does
//! nothing else: no filesystem, network, environment or secret access. Every
//! evaluation runs under a step budget and a wall-clock budget.

mod eval;
mod lex;
mod parse;

use std::fmt;
use std::time::Duration;

use serde_json::Value;

pub use eval::Budget;

/// Longest expression source accepted.
pub const MAX_SOURCE_BYTES: usize = 4096;

/// Evaluation budgets. Exceeding either is a [`ErrorKind::Limit`] error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_steps: u32,
    pub max_time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_steps: 10_000,
            max_time: Duration::from_millis(50),
        }
    }
}

/// The only data an expression can read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scope {
    pub event: Value,
    pub vault: Value,
    pub run: Value,
    /// `steps.<action id>.output`: values earlier steps of this run returned.
    pub steps: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Syntax,
    Eval,
    /// A step or time budget was exceeded.
    Limit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprError {
    pub kind: ErrorKind,
    pub message: String,
    /// Byte offset into the source where a syntax error was found. Evaluation
    /// errors carry none because the tree does not keep source spans.
    pub offset: Option<usize>,
}

impl ExprError {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            offset: None,
        }
    }

    /// Records where in the source the error was found, unless it already says.
    pub(crate) fn at(mut self, offset: usize) -> Self {
        self.offset.get_or_insert(offset);
        self
    }
}

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ExprError {}

/// A parsed expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    root: parse::Node,
}

impl Expr {
    /// Parses and statically checks identifiers and function names.
    pub fn parse(source: &str) -> Result<Self, ExprError> {
        parse::parse(source).map(|root| Self { root })
    }

    pub fn eval(&self, scope: &Scope, budget: &mut Budget) -> Result<Value, ExprError> {
        eval::eval(&self.root, scope, budget)
    }
}

/// Evaluates one `when` condition to a boolean under fresh budgets.
pub fn evaluate_condition(source: &str, scope: &Scope, limits: &Limits) -> Result<bool, ExprError> {
    let expr = Expr::parse(source)?;
    match expr.eval(scope, &mut Budget::new(limits))? {
        Value::Bool(result) => Ok(result),
        other => Err(ExprError::new(
            ErrorKind::Eval,
            format!(
                "condition `{source}` produced {}, not a boolean",
                type_name(&other)
            ),
        )),
    }
}

/// Text form used when a value is substituted into a template.
pub fn display(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub(crate) fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
        Value::Object(_) => "a map",
    }
}
