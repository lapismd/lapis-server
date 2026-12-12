//! Note criteria run through the read-only query path (SRV-WFL-020, SRV-WFL-021).
use lapis_workflow_core::criteria::{Param, compile};
use lapis_workflow_core::definition::{NoteMatches, QueryTrigger};
use serde_json::Value;

use crate::database::Database;
use crate::database::readonly::{SqlParam, SqlQuery, SqlRows};
use crate::services::{Error, Result};
use lapis_app_protocol::ErrorCode;

/// Largest total a preview reports.
const COUNT_CAP: u32 = 100_000;

/// Parameters a user's SQL may bind for one note.
const NOTE_PARAMS: [&str; 3] = ["path", "folder", "name"];

/// Criteria as a definition or preview request writes them.
#[derive(Debug, Clone)]
pub(super) enum Criteria {
    Filters(Value),
    Sql(String),
}

impl Criteria {
    pub(super) fn from_matches(matches: &NoteMatches) -> Option<Self> {
        match (&matches.filters, &matches.sql) {
            (Some(filters), None) => Some(Self::Filters(filters.clone())),
            (None, Some(sql)) => Some(Self::Sql(sql.clone())),
            _ => None,
        }
    }

    pub(super) fn from_query(query: &QueryTrigger) -> Option<Self> {
        match (&query.filters, &query.sql) {
            (Some(filters), None) => Some(Self::Filters(filters.clone())),
            (None, Some(sql)) => Some(Self::Sql(sql.clone())),
            _ => None,
        }
    }
}

/// Criteria turned into SQL that returns a `path` column.
#[derive(Debug, Clone)]
pub(super) struct Prepared {
    sql: String,
    params: Vec<(String, SqlParam)>,
    /// Whether the statement may read the event note's `:path`, `:folder` and `:name`.
    note_params: bool,
}

fn bound(param: Param) -> SqlParam {
    match param {
        Param::Text(text) => SqlParam::Text(text),
        Param::Integer(n) => SqlParam::Integer(n),
        Param::Real(n) => SqlParam::Real(n),
    }
}

fn invalid(message: impl AsRef<str>) -> Error {
    Error::new(ErrorCode::InvalidRequest, message.as_ref())
}

/// Compiles filters or validates SQL; nothing runs.
pub(super) fn prepare(criteria: &Criteria, note_params: bool) -> Result<Prepared> {
    match criteria {
        Criteria::Filters(filters) => {
            let compiled = compile(filters).map_err(|e| invalid(e.to_string()))?;
            Ok(Prepared {
                sql: compiled.sql,
                params: compiled
                    .params
                    .into_iter()
                    .map(|(name, param)| (name, bound(param)))
                    .collect(),
                note_params,
            })
        }
        Criteria::Sql(sql) => {
            let sql = sql.trim().trim_end_matches(';').trim().to_string();
            let names: &[&str] = if note_params { &NOTE_PARAMS } else { &[] };
            Database::check_readonly_sql(&sql, names)?;
            Ok(Prepared {
                sql,
                params: Vec::new(),
                note_params,
            })
        }
    }
}

/// The path, folder and name of a note as the views report them.
pub(super) fn note_params(path: &str) -> Vec<(String, SqlParam)> {
    let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    vec![
        ("path".into(), SqlParam::Text(path.into())),
        ("folder".into(), SqlParam::Text(folder.into())),
        ("name".into(), SqlParam::Text(name.into())),
    ]
}

impl Prepared {
    fn query(&self, sql: String, extra: Vec<(String, SqlParam)>, rows: usize) -> SqlQuery {
        let mut params = self.params.clone();
        params.extend(extra);
        // The engine refuses a bound name the statement never mentions.
        params.retain(|(name, _)| sql.contains(&format!(":{name}")));
        let mut query = SqlQuery::new(sql, params);
        query.max_rows = rows;
        query.allow_unused = true;
        query
    }

    /// Whether the criteria hold for `path` right now.
    pub(super) async fn matches(&self, database: &Database, path: &str) -> Result<bool> {
        if !self.note_params {
            return Err(invalid("these criteria do not take a note"));
        }
        let sql = format!(
            "SELECT 1 AS hit FROM ({}) WHERE path = :path LIMIT 1",
            self.sql
        );
        let rows = database
            .query_readonly(self.query(sql, note_params(path), 1))
            .await?;
        Ok(!rows.rows.is_empty())
    }

    /// Up to `limit` rows, which must include a `path` column.
    pub(super) async fn rows(&self, database: &Database, limit: usize) -> Result<SqlRows> {
        let rows = database
            .query_readonly(self.query(self.sql.clone(), Vec::new(), limit))
            .await?;
        if !rows.columns.iter().any(|column| column == "path") {
            return Err(invalid("the query must return a `path` column"));
        }
        Ok(rows)
    }

    /// How many rows the criteria produce, counted up to the engine's own cap.
    pub(super) async fn count(&self, database: &Database) -> Result<u32> {
        let sql = format!(
            "SELECT count(*) AS total FROM (SELECT 1 FROM ({}) LIMIT {COUNT_CAP})",
            self.sql
        );
        let rows = database
            .query_readonly(self.query(sql, Vec::new(), 1))
            .await?;
        let total = rows
            .rows
            .first()
            .and_then(|row| row.first())
            .and_then(Value::as_u64);
        Ok(total.map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX)))
    }
}
