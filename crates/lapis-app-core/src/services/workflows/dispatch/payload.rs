//! What the dispatcher knows about a note and the event payload it builds (SRV-WFL-022).
use lapis_app_protocol::database::indexed::records::IndexedRow;
use lapis_workflow_core::run::{MAX_PAYLOAD_BYTES, TriggerEvent};
use serde_json::{Map, Value, json};

const MAX_TAGS: usize = 100;
const MAX_PROPERTIES: usize = 100;
const MAX_VALUE_BYTES: usize = 1024;
/// Properties are dropped before the payload grows past this share of the limit.
const PROPERTY_BUDGET: usize = MAX_PAYLOAD_BYTES / 2;

/// A note as the index last described it.
#[derive(Debug, Clone, Default)]
pub(in crate::services::workflows) struct NoteInfo {
    pub path: String,
    pub folder: String,
    pub name: String,
    pub tags: Vec<String>,
    pub properties: Map<String, Value>,
}

impl NoteInfo {
    pub(in crate::services::workflows) fn bare(path: &str) -> Self {
        let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
        let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
        Self {
            path: path.into(),
            folder: folder.into(),
            name: name.into(),
            ..Self::default()
        }
    }

    pub(in crate::services::workflows) fn from_row(row: &IndexedRow) -> Self {
        let mut info = Self::bare(&row.file.path);
        info.tags = row
            .tags
            .iter()
            .map(|tag| tag.tag.trim_start_matches('#').to_string())
            .collect();
        info.properties = row
            .properties
            .iter()
            .map(|property| (property.name.clone(), property.value.clone()))
            .collect();
        info
    }
}

fn bounded_value(value: &Value) -> Value {
    if value.to_string().len() > MAX_VALUE_BYTES {
        Value::String("[too large]".into())
    } else {
        value.clone()
    }
}

/// The `event` a run sees: `kind`, `event`, `path`, `old_path`, `folder`,
/// `name`, `tags` and `properties`, bounded to the payload limit.
pub(in crate::services::workflows) fn event(
    event: &str,
    info: &NoteInfo,
    old_path: Option<&str>,
    chain_depth: u32,
) -> TriggerEvent {
    let mut properties = Map::new();
    let mut spent = 0;
    for (key, value) in info.properties.iter().take(MAX_PROPERTIES) {
        let value = bounded_value(value);
        spent += key.len() + value.to_string().len();
        if spent > PROPERTY_BUDGET {
            break;
        }
        properties.insert(key.clone(), value);
    }
    let payload = json!({
        "event": event,
        "path": info.path,
        "old_path": old_path,
        "folder": info.folder,
        "name": info.name,
        "tags": info.tags.iter().take(MAX_TAGS).collect::<Vec<_>>(),
        "properties": properties,
    });
    TriggerEvent::with_payload("note", payload)
        .unwrap_or_else(|_| TriggerEvent {
            kind: "note".into(),
            payload: json!({ "event": event, "path": info.path, "old_path": old_path }),
        })
        .with_chain_depth(chain_depth)
}
