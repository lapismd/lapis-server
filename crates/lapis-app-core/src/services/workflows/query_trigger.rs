//! Query triggers with edge semantics (SRV-WFL-025).
//!
//! A `metadata` query runs on its schedule and whenever the index changes.
//! By default an item fires when it enters the result set and not again until
//! it has left; `nonempty` and `threshold` fire when their condition becomes
//! true. Per-item state is persisted before any run starts, and a failing
//! query is recorded once as a skipped run instead of creating runs.
use std::collections::BTreeMap;
use std::time::Duration;

use lapis_workflow_core::definition::{Definition, QueryKind, QueryMode, QueryTrigger};
use lapis_workflow_core::run::TriggerEvent;
use serde_json::{Map, Value, json};

use super::criteria::{Criteria, prepare};
use super::scheduler::Scheduler;
use super::state::{QueryState, fingerprint, trigger_key};

/// Evaluation period when the trigger names none.
const DEFAULT_EVERY: Duration = Duration::from_secs(60);
/// Most items that may fire in one evaluation, and most listed in a payload.
const MAX_FIRES: usize = 20;
const MAX_LISTED: usize = 50;

type Row = (String, Map<String, Value>);

fn row_object(columns: &[String], row: &[Value]) -> Map<String, Value> {
    columns.iter().cloned().zip(row.iter().cloned()).collect()
}

impl Scheduler {
    pub(super) async fn query(
        &mut self,
        definition: &Definition,
        index: usize,
        query: &QueryTrigger,
        now: i64,
        changed: bool,
    ) {
        if query.kind == QueryKind::Metadata && self.core.database().is_none() {
            // Not an error: the database opens with the first client.
            return;
        }
        let key = trigger_key(&definition.name, index, query);
        let every = query.every.map_or(DEFAULT_EVERY, |every| every.0);
        let due = *self.query_next.entry(key.clone()).or_insert(now);
        if !changed && now < due {
            return;
        }
        self.query_next.insert(
            key.clone(),
            now + i64::try_from(every.as_millis()).unwrap_or(i64::MAX),
        );
        let prior = self.core.triggers().query(&key).cloned();
        match self.evaluate(query).await {
            Ok(rows) => self.settle(definition, query, &key, prior, rows),
            Err(message) => {
                let mut state = prior.unwrap_or_default();
                if state.error.as_deref() == Some(message.as_str()) {
                    return;
                }
                state.error = Some(message.clone());
                if self.core.triggers().set_query(&key, state).is_ok() {
                    let event = TriggerEvent {
                        kind: "query".into(),
                        payload: json!({ "type": "metadata" }),
                    };
                    self.core.record_skip(
                        definition,
                        event,
                        &format!("query trigger failed: {message}"),
                    );
                }
            }
        }
    }

    /// The current result rows as `(item key, row)`; any problem is a message.
    async fn evaluate(
        &self,
        query: &QueryTrigger,
    ) -> Result<Vec<(String, Map<String, Value>)>, String> {
        if query.kind != QueryKind::Metadata {
            return Err(
                format!("`{:?}` queries are not available on this host", query.kind).to_lowercase(),
            );
        }
        let database = self
            .core
            .database()
            .ok_or("the application database is not open")?;
        let criteria = Criteria::from_query(query).ok_or("the query needs `filters` or `sql`")?;
        let prepared = prepare(&criteria, false).map_err(|e| e.to_string())?;
        let rows = prepared
            .rows(&database, 500)
            .await
            .map_err(|e| e.to_string())?;
        if rows.truncated {
            return Err("the query returns more than 500 items".into());
        }
        let path = rows.columns.iter().position(|c| c == "path").unwrap_or(0);
        Ok(rows
            .rows
            .iter()
            .map(|row| {
                let key = row
                    .get(path)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                (key, row_object(&rows.columns, row))
            })
            .collect())
    }

    fn settle(
        &self,
        definition: &Definition,
        query: &QueryTrigger,
        key: &str,
        prior: Option<QueryState>,
        rows: Vec<(String, Map<String, Value>)>,
    ) {
        let items: BTreeMap<String, String> = rows
            .iter()
            .map(|(item, row)| (item.clone(), fingerprint(row)))
            .collect();
        let count = items.len();
        let before = prior.unwrap_or_default();
        let first = !before.baselined;
        let (fires, active): (Vec<&Row>, bool) = match query.mode {
            QueryMode::Transition => {
                let entered = rows
                    .iter()
                    .filter(|(item, _)| !before.items.contains_key(item));
                (if first { Vec::new() } else { entered.collect() }, false)
            }
            QueryMode::Nonempty | QueryMode::Threshold => {
                let wanted = if query.mode == QueryMode::Nonempty {
                    1
                } else {
                    query.threshold.unwrap_or(1)
                };
                let holds = count as u64 >= wanted.max(1);
                let rising = holds && !before.active;
                (
                    if rising {
                        rows.iter().take(1).collect()
                    } else {
                        Vec::new()
                    },
                    holds,
                )
            }
        };
        let state = QueryState {
            items,
            active,
            baselined: true,
            error: None,
        };
        // Persist first: a crash after this point skips a fire rather than repeating it.
        if self.core.triggers().set_query(key, state).is_err() {
            return;
        }
        let listed: Vec<&Map<String, Value>> =
            rows.iter().take(MAX_LISTED).map(|(_, row)| row).collect();
        for (item, row) in fires.into_iter().take(MAX_FIRES) {
            let payload = json!({
                "type": "metadata",
                "mode": format!("{:?}", query.mode).to_lowercase(),
                "path": item,
                "item": row,
                "count": count,
                "items": listed,
            });
            let event = TriggerEvent::with_payload("query", payload).unwrap_or(TriggerEvent {
                kind: "query".into(),
                payload: json!({ "path": item }),
            });
            self.core.start_triggered(definition, event);
        }
    }
}
