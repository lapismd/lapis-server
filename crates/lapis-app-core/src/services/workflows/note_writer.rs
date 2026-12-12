//! The vault's `NoteWriter` and own-write attribution (SRV-WFL-018, SRV-WFL-019).
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};

use async_trait::async_trait;
use lapis_app_protocol::{ErrorCode, ExpectedVersion};
use lapis_plugin_services::markdown::{content_hash, patch_frontmatter, read_frontmatter};
use lapis_workflow_core::executor::{Frontmatter, NoteWriter, WriteError};
use lapis_workflow_core::run::{Clock, OwnWrite};

use super::super::{Error, VaultService, operations};

/// How long a recorded write waits for the index to report it.
const TTL_MS: u64 = 120_000;
const MAX_ENTRIES: usize = 1024;

struct Entry {
    path: String,
    hash: String,
    write: OwnWrite,
    expires_ms: u64,
}

/// Writes made by runs, matched to the note events they cause by path and
/// content hash so a user's concurrent edit is never mistaken for one.
pub(super) struct OwnWrites {
    clock: Arc<dyn Clock>,
    entries: Mutex<VecDeque<Entry>>,
}

impl OwnWrites {
    pub(super) fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            entries: Mutex::default(),
        }
    }

    pub(super) fn record(&self, path: &str, hash: String, write: OwnWrite) {
        let now = self.clock.now_ms();
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|entry| entry.expires_ms > now);
        if entries.len() >= MAX_ENTRIES {
            entries.pop_front();
        }
        entries.push_back(Entry {
            path: path.into(),
            hash,
            write,
            expires_ms: now + TTL_MS,
        });
    }

    /// The run that wrote exactly this content to `path`, consumed once.
    pub(super) fn take(&self, path: &str, hash: &str) -> Option<OwnWrite> {
        let now = self.clock.now_ms();
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|entry| entry.expires_ms > now);
        let at = entries
            .iter()
            .position(|entry| entry.path == path && entry.hash == hash)?;
        entries.remove(at).map(|entry| entry.write)
    }
}

pub(super) struct VaultNoteWriter {
    vault: Weak<VaultService>,
    own_writes: Arc<OwnWrites>,
}

impl VaultNoteWriter {
    pub(super) fn new(vault: Weak<VaultService>, own_writes: Arc<OwnWrites>) -> Self {
        Self { vault, own_writes }
    }

    fn vault(&self) -> Result<Arc<VaultService>, WriteError> {
        self.vault
            .upgrade()
            .ok_or_else(|| WriteError::Other("the vault is closed".into()))
    }
}

fn failure(error: Error) -> WriteError {
    match error.code() {
        ErrorCode::Conflict => WriteError::Conflict,
        _ => WriteError::Other(error.to_string()),
    }
}

fn invalid(error: impl std::fmt::Display) -> WriteError {
    WriteError::Other(error.to_string())
}

#[async_trait]
impl NoteWriter for VaultNoteWriter {
    async fn read_frontmatter(&self, path: &str) -> Result<(String, Frontmatter), WriteError> {
        let vault = self.vault()?;
        let state = vault.lock().map_err(failure)?;
        let snapshot = operations::read(&state, path).map_err(failure)?;
        let properties = read_frontmatter(&snapshot.text).map_err(invalid)?;
        Ok((snapshot.version, properties))
    }

    async fn write_frontmatter_if_version(
        &self,
        path: &str,
        version: &str,
        frontmatter: &Frontmatter,
        attribution: &OwnWrite,
    ) -> Result<(), WriteError> {
        let vault = self.vault()?;
        let state = vault.lock().map_err(failure)?;
        let expected = ExpectedVersion::Version {
            version: version.into(),
        };
        let snapshot =
            operations::guard_existing_write(&state, path, &expected, None).map_err(failure)?;
        let current = read_frontmatter(&snapshot.text).map_err(invalid)?;
        let set: Frontmatter = frontmatter
            .iter()
            .filter(|(key, value)| current.get(*key) != Some(*value))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let remove: Vec<String> = current
            .keys()
            .filter(|key| !frontmatter.contains_key(*key))
            .cloned()
            .collect();
        if set.is_empty() && remove.is_empty() {
            return Ok(());
        }
        let text = patch_frontmatter(&snapshot.text, &set, &remove).map_err(invalid)?;
        // Record before the write so the index can never report it first.
        self.own_writes
            .record(path, content_hash(&text), attribution.clone());
        operations::write(&state, path, &text, &expected, None).map_err(failure)?;
        Ok(())
    }
}
