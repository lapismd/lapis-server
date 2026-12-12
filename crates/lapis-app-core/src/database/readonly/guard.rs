//! Statement guard for workflow SQL (SRV-WFL-020).
//!
//! The statement is parsed with the same parser the engine uses, so what is
//! checked is what runs. Exactly one `SELECT` or `WITH ... SELECT` may read
//! the four metadata views, call an allow-listed function and bind named
//! parameters the caller supplied. Everything else is refused by name.

use std::collections::HashSet;

use turso_parser::ast::{Cmd, Stmt};
use turso_parser::parser::Parser;

use super::walk::Walker;

/// The only relations a workflow query may read.
pub const VIEWS: [&str; 4] = ["notes", "note_properties", "note_tags", "note_links"];

/// The scalar and aggregate functions a workflow query may call.
pub const FUNCTIONS: &[&str] = &[
    "abs",
    "avg",
    "coalesce",
    "count",
    "date",
    "datetime",
    "glob",
    "group_concat",
    "ifnull",
    "iif",
    "instr",
    "julianday",
    "length",
    "like",
    "lower",
    "ltrim",
    "max",
    "min",
    "nullif",
    "replace",
    "round",
    "rtrim",
    "strftime",
    "substr",
    "substring",
    "sum",
    "time",
    "total",
    "trim",
    "typeof",
    "unixepoch",
    "upper",
    "unlikely",
];

/// Joins at most this many tables or views in one FROM clause.
pub const MAX_SOURCES: usize = 4;

/// Validates `sql` and returns the parameter names it uses (without `:`).
pub fn check(sql: &str, allowed_params: &HashSet<String>) -> Result<HashSet<String>, String> {
    if sql.trim().is_empty() {
        return Err("the SQL query is empty".into());
    }
    let mut parser = Parser::new(sql.as_bytes());
    let command = match parser.next_cmd() {
        Ok(Some(command)) => command,
        Ok(None) => return Err("the SQL query is empty".into()),
        Err(error) => return Err(format!("SQL syntax error: {error}")),
    };
    let select = match command {
        Cmd::Stmt(Stmt::Select(select)) => select,
        Cmd::Stmt(_) => return Err("only a SELECT or WITH query is allowed".into()),
        Cmd::Explain(_) | Cmd::ExplainQueryPlan(_) => {
            return Err("EXPLAIN is not allowed".into());
        }
    };
    match parser.next_cmd() {
        Ok(None) => {}
        Ok(Some(_)) => return Err("only one SQL statement is allowed".into()),
        Err(_) => return Err("only one SQL statement is allowed".into()),
    }
    let mut walker = Walker::new(allowed_params);
    walker.select(&select)?;
    Ok(walker.into_used_params())
}
