//! Note events from index changes (SRV-WFL-022).
//!
//! The dispatcher keeps a path to content-hash baseline of the indexed notes.
//! A change set is compared with it, so pre-existing notes raise nothing, and
//! `reset` change sets fall back to diffing the whole manifest.
use std::collections::HashMap;

use lapis_app_protocol::database::changes::{ChangeDomain, ChangeSet};
use lapis_app_protocol::database::indexed::queries::ManifestQuery;
use lapis_workflow_core::definition::NoteEvent;

use crate::database::Database;
use crate::services::Result;

const PAGE: usize = 500;

/// One classified note event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::services::workflows) struct Change {
    pub event: NoteEvent,
    pub path: String,
    pub old_path: Option<String>,
    /// Content hash after the change; absent for a delete.
    pub hash: Option<String>,
}

/// Markdown notes outside `.lapis/` and every other hidden folder.
pub(in crate::services::workflows) fn is_note(path: &str) -> bool {
    let markdown = path.rsplit_once('.').is_some_and(|(_, ext)| {
        ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
    });
    markdown && !path.split('/').any(|part| part.starts_with('.'))
}

#[derive(Default)]
pub(in crate::services::workflows) struct Baseline {
    hashes: HashMap<String, String>,
}

impl Baseline {
    pub(in crate::services::workflows) fn paths(&self) -> impl Iterator<Item = &String> {
        self.hashes.keys()
    }

    async fn manifest(database: &Database) -> Result<HashMap<String, String>> {
        let mut hashes = HashMap::new();
        let mut after = None;
        loop {
            let page = database
                .list_indexed_file_manifest(ManifestQuery {
                    after: after.take(),
                    limit: Some(PAGE),
                    paths: Vec::new(),
                })
                .await?;
            hashes.extend(
                page.rows
                    .into_iter()
                    .filter(|file| is_note(&file.path))
                    .map(|file| (file.path, file.hash)),
            );
            match page.next_cursor {
                Some(cursor) => after = Some(cursor),
                None => return Ok(hashes),
            }
        }
    }

    pub(in crate::services::workflows) async fn load(database: &Database) -> Result<Self> {
        Ok(Self {
            hashes: Self::manifest(database).await?,
        })
    }

    /// Compares the whole manifest with the baseline; used after a reset or a lag.
    pub(in crate::services::workflows) async fn resync(
        &mut self,
        database: &Database,
    ) -> Result<Vec<Change>> {
        let current = Self::manifest(database).await?;
        let mut changes = Vec::new();
        for (path, hash) in &current {
            match self.hashes.get(path) {
                None => changes.push(Change::new(NoteEvent::Create, path, Some(hash.clone()))),
                Some(old) if old != hash => {
                    changes.push(Change::new(NoteEvent::Modify, path, Some(hash.clone())));
                }
                _ => {}
            }
        }
        for path in self
            .hashes
            .keys()
            .filter(|path| !current.contains_key(*path))
        {
            changes.push(Change::new(NoteEvent::Delete, path, None));
        }
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        self.hashes = current;
        Ok(changes)
    }

    /// Classifies one committed change set.
    pub(in crate::services::workflows) async fn apply(
        &mut self,
        database: &Database,
        change: &ChangeSet,
    ) -> Result<Vec<Change>> {
        if !change
            .domains
            .iter()
            .any(|domain| matches!(domain, ChangeDomain::Metadata))
        {
            return Ok(Vec::new());
        }
        if change.reset == Some(true) {
            return self.resync(database).await;
        }
        let mut changes = Vec::new();
        let mut moved = std::collections::HashSet::new();
        for pair in change.renamed.iter().flatten() {
            moved.insert(pair.old_path.clone());
            moved.insert(pair.new_path.clone());
            if !is_note(&pair.old_path) && !is_note(&pair.new_path) {
                continue;
            }
            let row = database.get_indexed_file(&pair.new_path).await?;
            let old = self.hashes.remove(&pair.old_path);
            let hash = row.map(|row| row.file.hash).or(old.clone());
            let Some(hash) = hash.filter(|_| is_note(&pair.new_path)) else {
                continue;
            };
            self.hashes.insert(pair.new_path.clone(), hash.clone());
            changes.push(match old {
                Some(_) => Change {
                    event: NoteEvent::Rename,
                    path: pair.new_path.clone(),
                    old_path: Some(pair.old_path.clone()),
                    hash: Some(hash),
                },
                None => Change::new(NoteEvent::Create, &pair.new_path, Some(hash)),
            });
        }
        for path in change
            .paths
            .iter()
            .filter(|p| is_note(p) && !moved.contains(*p))
        {
            let row = database.get_indexed_file(path).await?;
            match (self.hashes.get(path), row) {
                (None, Some(row)) => {
                    self.hashes.insert(path.clone(), row.file.hash.clone());
                    changes.push(Change::new(NoteEvent::Create, path, Some(row.file.hash)));
                }
                (Some(old), Some(row)) if *old != row.file.hash => {
                    self.hashes.insert(path.clone(), row.file.hash.clone());
                    changes.push(Change::new(NoteEvent::Modify, path, Some(row.file.hash)));
                }
                (Some(_), None) => {
                    self.hashes.remove(path);
                    changes.push(Change::new(NoteEvent::Delete, path, None));
                }
                _ => {}
            }
        }
        Ok(changes)
    }
}

impl Change {
    fn new(event: NoteEvent, path: &str, hash: Option<String>) -> Self {
        Self {
            event,
            path: path.into(),
            old_path: None,
            hash,
        }
    }
}
