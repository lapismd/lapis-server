use async_trait::async_trait;
use serde_json::{Map, Value};

use crate::run::OwnWrite;

/// Frontmatter properties of one note.
pub type Frontmatter = Map<String, Value>;

/// Why a note write did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// The note changed since it was read; read again and retry.
    Conflict,
    Other(String),
}

/// The host's way to read and write note frontmatter (SRV-WFL-018).
///
/// Writes are compare-and-set on an opaque version so a workflow never
/// overwrites a change it did not see. Each write carries the writing run's
/// identity so the host can recognise the resulting note event (SRV-WFL-019).
#[async_trait]
pub trait NoteWriter: Send + Sync {
    /// Current opaque version and frontmatter of a vault-relative note path.
    async fn read_frontmatter(&self, path: &str) -> Result<(String, Frontmatter), WriteError>;

    /// Replaces the frontmatter only if the note is still at `version`.
    async fn write_frontmatter_if_version(
        &self,
        path: &str,
        version: &str,
        frontmatter: &Frontmatter,
        attribution: &OwnWrite,
    ) -> Result<(), WriteError>;
}
