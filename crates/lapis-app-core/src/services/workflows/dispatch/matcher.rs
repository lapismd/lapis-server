//! Cheap trigger filters: events, path globs, tags and frontmatter (SRV-WFL-022).
use globset::{GlobBuilder, GlobSetBuilder};
use lapis_workflow_core::definition::{NoteEvent, NoteTrigger};
use serde_json::Value;

use super::payload::NoteInfo;

/// An empty `events` list means every kind.
pub(in crate::services::workflows) fn event_allowed(
    trigger: &NoteTrigger,
    event: NoteEvent,
) -> bool {
    trigger.events.is_empty() || trigger.events.contains(&event)
}

/// Globs use `/` as a separator; a pattern without one also tries the file name.
pub(in crate::services::workflows) fn path_allowed(trigger: &NoteTrigger, path: &str) -> bool {
    if trigger.paths.is_empty() {
        return true;
    }
    let mut set = GlobSetBuilder::new();
    for pattern in &trigger.paths {
        match GlobBuilder::new(pattern).literal_separator(true).build() {
            Ok(glob) => {
                set.add(glob);
            }
            Err(_) => return false,
        }
    }
    let Ok(set) = set.build() else { return false };
    let file = path.rsplit('/').next().unwrap_or(path);
    set.is_match(path)
        || trigger
            .paths
            .iter()
            .any(|pattern| !pattern.contains('/') && set.is_match(file))
}

fn normalized(tag: &str) -> String {
    tag.trim().trim_start_matches('#').to_lowercase()
}

/// Any listed tag, or a tag nested beneath it, matches.
pub(in crate::services::workflows) fn tags_allowed(trigger: &NoteTrigger, info: &NoteInfo) -> bool {
    if trigger.tags.is_empty() {
        return true;
    }
    let have: Vec<String> = info.tags.iter().map(|tag| normalized(tag)).collect();
    trigger.tags.iter().map(|tag| normalized(tag)).any(|want| {
        have.iter()
            .any(|tag| *tag == want || tag.starts_with(&format!("{want}/")))
    })
}

fn same(property: &Value, wanted: &Value) -> bool {
    match (property, wanted) {
        (Value::Array(items), wanted) if !wanted.is_array() => {
            items.iter().any(|i| same(i, wanted))
        }
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (a, b) => a == b,
    }
}

/// Every listed property must equal the note's value, or be one of its list items.
pub(in crate::services::workflows) fn frontmatter_allowed(
    trigger: &NoteTrigger,
    info: &NoteInfo,
) -> bool {
    trigger.frontmatter.iter().all(|(key, wanted)| {
        let Ok(wanted) = serde_json::to_value(wanted) else {
            return false;
        };
        info.properties
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case(key) && same(value, &wanted))
    })
}
