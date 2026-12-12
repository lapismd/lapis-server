use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::OwnedSemaphorePermit;

use crate::database::{engine, invalid};
use crate::services::{Error, Result};
use lapis_app_protocol::ErrorCode;

/// Most rows one query may return.
pub const MAX_ROWS: usize = 500;
/// Most serialized result bytes one query may return.
pub const MAX_RESULT_BYTES: usize = 1024 * 1024;
/// Longest accepted statement text.
pub const MAX_SQL_BYTES: usize = 8 * 1024;
/// Wall-clock budget when the caller names none.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);

/// A bound value; only named parameters bind, never positional ones.
#[derive(Debug, Clone, PartialEq)]
pub enum SqlParam {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
}

#[derive(Debug, Clone)]
pub struct SqlQuery {
    pub sql: String,
    /// `(name, value)` without the leading `:`; the statement may use only these.
    pub params: Vec<(String, SqlParam)>,
    pub max_rows: usize,
    pub timeout: Duration,
    /// Permit a supplied parameter the statement does not read.
    pub allow_unused: bool,
}

impl SqlQuery {
    pub fn new(sql: impl Into<String>, params: Vec<(String, SqlParam)>) -> Self {
        Self {
            sql: sql.into(),
            params,
            max_rows: MAX_ROWS,
            timeout: DEFAULT_TIMEOUT,
            allow_unused: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SqlRows {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    /// More rows existed than the row or byte cap allowed.
    pub truncated: bool,
}

fn json(value: turso::Value) -> Value {
    match value {
        turso::Value::Null => Value::Null,
        turso::Value::Integer(n) => Value::from(n),
        turso::Value::Real(n) => serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number),
        turso::Value::Text(text) => Value::String(text),
        turso::Value::Blob(bytes) => Value::String(format!("<blob {} bytes>", bytes.len())),
    }
}

fn bind(params: Vec<(String, SqlParam)>) -> Vec<(String, turso::Value)> {
    params
        .into_iter()
        .map(|(name, value)| {
            let value = match value {
                SqlParam::Null => turso::Value::Null,
                SqlParam::Integer(n) => turso::Value::Integer(n),
                SqlParam::Real(n) => turso::Value::Real(n),
                SqlParam::Text(text) => turso::Value::Text(text),
            };
            (format!(":{name}"), value)
        })
        .collect()
}

struct Budget {
    deadline: Instant,
    stop: Arc<AtomicBool>,
}

impl Budget {
    fn expired(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || Instant::now() >= self.deadline
    }
}

async fn read(connection: &turso::Connection, query: SqlQuery, budget: Budget) -> Result<SqlRows> {
    let mut pragma = connection
        .query("PRAGMA query_only=1", ())
        .await
        .map_err(engine)?;
    while pragma.next().await.map_err(engine)?.is_some() {}
    drop(pragma);
    let cap = query.max_rows.clamp(1, MAX_ROWS);
    let mut rows = connection
        .query(&query.sql, bind(query.params))
        .await
        .map_err(|error| invalid(&format!("SQL could not run: {error}")))?;
    let columns = rows.column_names();
    let mut out = Vec::new();
    let mut bytes = 0usize;
    let mut truncated = false;
    while let Some(row) = rows
        .next()
        .await
        .map_err(|error| invalid(&format!("SQL could not run: {error}")))?
    {
        if budget.expired() {
            return Err(Error::new(
                ErrorCode::Busy,
                "SQL query exceeded its time limit",
            ));
        }
        if out.len() >= cap {
            truncated = true;
            break;
        }
        let values: Vec<Value> = (0..columns.len())
            .map(|i| row.get_value(i).map(json).map_err(engine))
            .collect::<Result<_>>()?;
        bytes = bytes.saturating_add(Value::Array(values.clone()).to_string().len());
        if bytes > MAX_RESULT_BYTES {
            truncated = true;
            break;
        }
        out.push(values);
    }
    Ok(SqlRows {
        columns,
        rows: out,
        truncated,
    })
}

/// Runs on a blocking thread with its own connection; the caller stops
/// waiting at the deadline and the thread stops at its next row or I/O wait.
pub(super) async fn execute(
    database: turso::Database,
    query: SqlQuery,
    permit: OwnedSemaphorePermit,
) -> Result<SqlRows> {
    let timeout = query.timeout;
    let stop = Arc::new(AtomicBool::new(false));
    let budget = Budget {
        deadline: Instant::now() + timeout,
        stop: stop.clone(),
    };
    let handle = tokio::runtime::Handle::current();
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let connection = database.connect().map_err(engine)?;
        handle.block_on(read(&connection, query, budget))
    });
    match tokio::time::timeout(timeout, task).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err(Error::new(ErrorCode::Io, "SQL query was interrupted")),
        Err(_) => {
            stop.store(true, Ordering::Relaxed);
            Err(Error::new(
                ErrorCode::Busy,
                "SQL query exceeded its time limit",
            ))
        }
    }
}
