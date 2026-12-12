use lapis_workflow_core::definition::{NoteEvent, Trigger};
use lapis_workflow_core::run::{ChainDecision, decide_chain};

use super::payload::{self, NoteInfo};
use super::pending::Pending;
use super::{Dispatcher, Key, event_name, matcher};
use crate::services::workflows::criteria::{Criteria, prepare};

impl Dispatcher {
    /// Applies the content filters and criteria to one due event and starts
    /// its run. A problem that stops a run is recorded as a skipped run.
    pub(super) async fn fire(&self, key: &Key, pending: Pending) {
        let (name, index, path) = key;
        let active = self.core.active();
        let Some(item) = active.iter().find(|item| item.definition.name == *name) else {
            return;
        };
        let definition = &item.definition;
        let Some(Trigger::Note(note)) = definition.on.get(*index) else {
            return;
        };
        if !matcher::event_allowed(note, pending.event) || !matcher::path_allowed(note, path) {
            return;
        }
        let chain = match decide_chain(pending.own_write.as_ref(), name, note.include_own_writes) {
            ChainDecision::Run { chain_depth } => chain_depth,
            ChainDecision::IgnoreOwnWrite => return,
            limit @ ChainDecision::DepthLimit { .. } => {
                let event =
                    payload::event(event_name(pending.event), &NoteInfo::bare(path), None, 0);
                let reason = limit.reason().unwrap_or_default();
                self.core.record_skip(definition, event, &reason);
                return;
            }
        };
        let deleted = pending.event == NoteEvent::Delete;
        let info = if deleted {
            pending.snapshot.as_ref().map(|s| s.info.clone())
        } else {
            match self.database.get_indexed_file(path).await {
                Ok(Some(row)) => Some(NoteInfo::from_row(&row)),
                // Gone again before the window closed; its delete event follows.
                Ok(None) => return,
                Err(error) => {
                    let event = payload::event(
                        event_name(pending.event),
                        &NoteInfo::bare(path),
                        None,
                        chain,
                    );
                    self.core.record_skip(
                        definition,
                        event,
                        &format!("could not read the note: {error}"),
                    );
                    return;
                }
            }
        };
        let needs_state =
            note.matches.is_some() || !note.tags.is_empty() || !note.frontmatter.is_empty();
        let Some(info) = info.or_else(|| (!needs_state).then(|| NoteInfo::bare(path))) else {
            let event = payload::event(
                event_name(pending.event),
                &NoteInfo::bare(path),
                None,
                chain,
            );
            let reason =
                "the deleted note has no indexed snapshot to evaluate its criteria against";
            self.core.record_skip(definition, event, reason);
            return;
        };
        if !matcher::tags_allowed(note, &info) || !matcher::frontmatter_allowed(note, &info) {
            return;
        }
        if let Some(criteria) = note.matches.as_ref().and_then(Criteria::from_matches) {
            let verdict = if deleted {
                Ok(pending
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.matches.get(&(name.clone(), *index)).copied())
                    .unwrap_or(false))
            } else {
                match prepare(&criteria, true) {
                    Ok(prepared) => prepared.matches(&self.database, path).await,
                    Err(error) => Err(error),
                }
            };
            match verdict {
                Ok(true) => {}
                Ok(false) => return,
                Err(error) => {
                    let event = payload::event(event_name(pending.event), &info, None, chain);
                    self.core.record_skip(
                        definition,
                        event,
                        &format!("note criteria failed: {error}"),
                    );
                    return;
                }
            }
        }
        let event = payload::event(
            event_name(pending.event),
            &info,
            pending.old_path.as_deref(),
            chain,
        );
        self.core.start_triggered(definition, event);
    }
}
