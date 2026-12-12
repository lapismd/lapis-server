//! Last indexed state of notes a delete trigger may need (LN-PLUG-168).
//!
//! A deleted note is no longer in the views, so criteria for delete events
//! are answered from what was true while it was indexed.
use std::collections::HashMap;

use lapis_workflow_core::definition::{NoteEvent, NoteTrigger, Trigger};

use super::payload::NoteInfo;
use crate::database::Database;
use crate::services::workflows::active::Active;
use crate::services::workflows::criteria::{Criteria, prepare};

/// Most snapshots kept; a vault with more raises no delete criteria events
/// for the rest and says so in the run it skips.
pub(super) const MAX_SNAPSHOTS: usize = 5000;

/// `(workflow name, trigger index)`.
pub(super) type TriggerId = (String, usize);

#[derive(Clone)]
pub(super) struct Snapshot {
    pub info: NoteInfo,
    /// Whether each delete-capable trigger's `matches` held.
    pub matches: HashMap<TriggerId, bool>,
}

/// Whether a trigger's criteria can only be answered while the note exists.
pub(super) fn needs_snapshot(trigger: &NoteTrigger) -> bool {
    let deletes = trigger.events.is_empty() || trigger.events.contains(&NoteEvent::Delete);
    deletes
        && (trigger.matches.is_some()
            || !trigger.tags.is_empty()
            || !trigger.frontmatter.is_empty())
}

/// Delete-capable note triggers that need a snapshot.
pub(super) fn snapshot_triggers(active: &[Active]) -> Vec<(TriggerId, &NoteTrigger)> {
    let mut found = Vec::new();
    for item in active {
        for (index, trigger) in item.definition.on.iter().enumerate() {
            if let Trigger::Note(note) = trigger
                && needs_snapshot(note)
            {
                found.push(((item.definition.name.clone(), index), note));
            }
        }
    }
    found
}

/// Captures `path` as indexed now, evaluating each trigger's `matches`.
pub(super) async fn capture(
    database: &Database,
    triggers: &[(TriggerId, &NoteTrigger)],
    path: &str,
) -> Option<Snapshot> {
    let row = database.get_indexed_file(path).await.ok()??;
    let mut matches = HashMap::new();
    for (id, trigger) in triggers {
        let Some(criteria) = trigger.matches.as_ref().and_then(Criteria::from_matches) else {
            continue;
        };
        let hit = match prepare(&criteria, true) {
            Ok(prepared) => prepared.matches(database, path).await.unwrap_or(false),
            Err(_) => false,
        };
        matches.insert(id.clone(), hit);
    }
    Some(Snapshot {
        info: NoteInfo::from_row(&row),
        matches,
    })
}
