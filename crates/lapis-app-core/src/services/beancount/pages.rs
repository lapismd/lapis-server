use super::{Collection, invalid};
use crate::services::{Error, Result};
use lapis_app_protocol::{ErrorCode, plugin_services::valid_service_value};
use serde_json::{Value, json};

pub(super) fn page(
    snapshot: Value,
    version: &str,
    collection: Collection,
    cursor: Option<String>,
    limit: Option<u16>,
) -> Result<Value> {
    let rows: Vec<_> = match collection {
        Collection::Connections => snapshot["connections"]
            .as_object()
            .ok_or_else(|| invalid("Invalid bank connections"))?
            .iter()
            .map(|(id, value)| json!({"id":id,"value":value}))
            .collect(),
        Collection::Transactions => snapshot["transactions"]
            .as_object()
            .ok_or_else(|| invalid("Invalid bank transactions"))?
            .iter()
            .map(|(id, value)| json!({"id":id,"value":value}))
            .collect(),
        Collection::Operations => snapshot["operations"]
            .as_array()
            .ok_or_else(|| invalid("Invalid bank operations"))?
            .iter()
            .map(|value| {
                let mut summary = value.clone();
                let records = summary
                    .as_object_mut()
                    .expect("Serialized operation")
                    .remove("transactions");
                summary["recordsAvailable"] =
                    json!(records.is_some_and(|records| records.is_object()));
                json!({"id":value["id"],"value":summary})
            })
            .collect(),
        Collection::Batches => snapshot["batches"]
            .as_array()
            .ok_or_else(|| invalid("Invalid bank batches"))?
            .iter()
            .map(|value| json!({"id":value["id"],"value":value}))
            .collect(),
    };
    slice(rows, version, cursor, limit)
}

pub(super) fn run(
    snapshot: Value,
    version: &str,
    run: &str,
    cursor: Option<String>,
    limit: Option<u16>,
) -> Result<Value> {
    let operation = snapshot["operations"]
        .as_array()
        .and_then(|operations| {
            operations
                .iter()
                .find(|operation| operation["id"].as_str() == Some(run))
        })
        .ok_or_else(|| invalid("Unknown bank run"))?;
    let records = operation["transactions"].as_object().ok_or_else(|| {
        Error::new(
            ErrorCode::Conflict,
            "Run records unavailable for legacy or incomplete operation",
        )
    })?;
    let rows = records
        .iter()
        .map(|(id, value)| json!({"id":id,"value":value}))
        .collect();
    slice(rows, version, cursor, limit)
}

fn slice(
    rows: Vec<Value>,
    version: &str,
    cursor: Option<String>,
    limit: Option<u16>,
) -> Result<Value> {
    let limit = limit.unwrap_or(50) as usize;
    if limit == 0 || limit > 100 {
        return Err(invalid("Invalid bank page size"));
    }
    let start = if let Some(cursor) = cursor {
        let (saved, offset) = cursor
            .split_once(':')
            .ok_or_else(|| invalid("Invalid bank cursor"))?;
        if saved != version {
            return Err(Error::new(
                ErrorCode::Conflict,
                "Bank records changed; refresh before paging",
            ));
        }
        offset
            .parse::<usize>()
            .map_err(|_| invalid("Invalid bank cursor"))?
    } else {
        0
    };
    if start > rows.len() {
        return Err(invalid("Invalid bank cursor"));
    }
    let mut items = Vec::new();
    let mut end = start;
    for row in rows.iter().skip(start).take(limit) {
        items.push(row.clone());
        let candidate = json!({"version":version,"items":items,"next":format!("{version}:{}",end+1),"total":rows.len()});
        if !valid_service_value(&candidate) {
            items.pop();
            if items.is_empty() {
                return Err(invalid("Bank record exceeds the observation budget"));
            }
            break;
        }
        end += 1;
    }
    Ok(
        json!({"version":version,"items":items,"next":(end < rows.len()).then(||format!("{version}:{end}")),"total":rows.len()}),
    )
}
