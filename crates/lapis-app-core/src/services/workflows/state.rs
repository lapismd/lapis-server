//! Trigger state persisted in host storage next to approvals (SRV-WFL-024, SRV-WFL-025).
//!
//! The last fire time of each schedule and the per-item fingerprints of each
//! query trigger survive a restart so that neither replays nor duplicates.
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Atomically replaces `path`, as approvals do.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let directory = path.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// What a query trigger remembers between evaluations.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct QueryState {
    /// Item key to row fingerprint for everything currently in the result set.
    pub items: BTreeMap<String, String>,
    /// For `nonempty` and `threshold`: the condition held at the last evaluation.
    pub active: bool,
    /// A first evaluation has recorded what was already there.
    #[serde(default)]
    pub baselined: bool,
    /// The last recorded evaluation error, so a repeat is not recorded again.
    pub error: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    schedule: BTreeMap<String, i64>,
    query: BTreeMap<String, QueryState>,
}

pub(super) struct TriggerState {
    path: PathBuf,
    file: File,
}

/// Identifies one trigger of one workflow; editing the trigger starts it afresh.
pub(super) fn trigger_key(workflow: &str, index: usize, trigger: &impl Serialize) -> String {
    let digest = Sha256::digest(serde_json::to_vec(trigger).unwrap_or_default());
    format!("{workflow}#{index}#{}", hex(&digest[..6]))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Stable digest of one result row.
pub(super) fn fingerprint(row: &impl Serialize) -> String {
    hex(&Sha256::digest(serde_json::to_vec(row).unwrap_or_default())[..8])
}

impl TriggerState {
    /// A missing or unreadable file means nothing has fired, the safe state.
    pub(super) fn load(path: PathBuf) -> Self {
        let file = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { path, file }
    }

    pub(super) fn last_fired(&self, key: &str) -> Option<i64> {
        self.file.schedule.get(key).copied()
    }

    pub(super) fn set_last_fired(&mut self, key: &str, at_ms: i64) -> std::io::Result<()> {
        self.file.schedule.insert(key.into(), at_ms);
        self.save()
    }

    pub(super) fn query(&self, key: &str) -> Option<&QueryState> {
        self.file.query.get(key)
    }

    pub(super) fn set_query(&mut self, key: &str, state: QueryState) -> std::io::Result<()> {
        if self.file.query.get(key) == Some(&state) {
            return Ok(());
        }
        self.file.query.insert(key.into(), state);
        self.save()
    }

    fn save(&self) -> std::io::Result<()> {
        write_atomic(&self.path, &serde_json::to_vec_pretty(&self.file)?)
    }
}
