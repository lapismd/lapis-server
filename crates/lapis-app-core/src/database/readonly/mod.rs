//! Read-only SQL over the four metadata views (SRV-WFL-020).
//!
//! A statement passes the guard, then runs on its own query-only connection
//! on a blocking thread so a slow query never stalls the database worker.
//! Rows, bytes and wall-clock time are capped.

mod guard;
mod run;
mod walk;

pub use guard::{FUNCTIONS, MAX_SOURCES, VIEWS};
pub use run::{
    DEFAULT_TIMEOUT, MAX_RESULT_BYTES, MAX_ROWS, MAX_SQL_BYTES, SqlParam, SqlQuery, SqlRows,
};

use std::collections::HashSet;

use tokio::sync::Semaphore;

use super::{Database, closed, invalid};
use crate::services::{Error, Result};
use lapis_app_protocol::ErrorCode;

/// Queries that may run at once per database.
pub(super) const CONCURRENT_QUERIES: usize = 2;
/// How long closing waits for a query that outlived its caller.
pub(super) const DRAIN_GRACE: std::time::Duration = std::time::Duration::from_secs(10);

pub(super) fn slots() -> std::sync::Arc<Semaphore> {
    std::sync::Arc::new(Semaphore::new(CONCURRENT_QUERIES))
}

impl Database {
    /// Validates a statement without running it.
    pub fn check_readonly_sql(sql: &str, params: &[&str]) -> Result<()> {
        let allowed: HashSet<String> = params.iter().map(|name| (*name).to_string()).collect();
        guard::check(sql, &allowed)
            .map(|_| ())
            .map_err(|message| invalid(&message))
    }

    /// Runs one validated `SELECT`/`WITH` over the metadata views.
    pub async fn query_readonly(&self, query: SqlQuery) -> Result<SqlRows> {
        if query.sql.len() > MAX_SQL_BYTES {
            return Err(invalid(&format!("SQL exceeds {MAX_SQL_BYTES} bytes")));
        }
        let allowed: HashSet<String> = query.params.iter().map(|(n, _)| n.clone()).collect();
        let used = guard::check(&query.sql, &allowed).map_err(|message| invalid(&message))?;
        if let Some(missing) = allowed.iter().find(|name| !used.contains(*name)) {
            // A parameter nobody reads is a caller mistake, not a silent no-op.
            if !query.allow_unused {
                return Err(invalid(&format!("parameter :{missing} is never used")));
            }
        }
        let permit = self
            .query_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::new(ErrorCode::Busy, "Too many SQL queries are running"))?;
        let database = self
            .readers
            .lock()
            .map_err(|_| closed())?
            .clone()
            .ok_or_else(closed)?;
        run::execute(database, query, permit).await
    }
}
