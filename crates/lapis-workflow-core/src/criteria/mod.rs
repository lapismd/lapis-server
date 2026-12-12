//! Note criteria compiled to SQL over the metadata views (SRV-WFL-021).
//!
//! `{and|or|not: [...]}` filter groups in the Bases shape become one
//! `SELECT n.path AS path FROM notes n WHERE ...` statement. Every value is a
//! named parameter; nothing a user wrote is spliced into the SQL text.

mod column;
mod compile;
mod value;

pub use compile::compile;
pub use value::Param;

/// A compiled filter: SQL text plus the parameters it binds.
#[derive(Debug, Clone, PartialEq)]
pub struct Compiled {
    pub sql: String,
    pub params: Vec<(String, Param)>,
}

/// Why a filter group could not be compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CriteriaError(pub String);

impl std::fmt::Display for CriteriaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CriteriaError {}

pub(crate) fn error<T>(message: impl Into<String>) -> Result<T, CriteriaError> {
    Err(CriteriaError(message.into()))
}
