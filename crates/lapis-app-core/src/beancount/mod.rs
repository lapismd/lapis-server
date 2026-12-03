mod presentation;
mod provider;
pub use provider::{BankBrokerFactory, BankModuleProvider};
mod sync;
mod sync_history;
mod sync_model;
pub use sync::{BankProvider, BankSyncService};
pub use sync_model::{BankAccount, BankConnection};
// Vault-local bank records. Hosts retain project admission and credentials.
use crate::vault::{VaultRoot, WriteOptions};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
};
use uuid::Uuid;

const MAX_BYTES: usize = 32 * 1024 * 1024;
const STATE: &str = "state.json";
const LOCK: &str = ".owner.lock";

#[derive(Clone, Debug, PartialEq)]
pub struct BankRecordSnapshot {
    pub version: String,
    pub value: Value,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    schema: u32,
    vault: Uuid,
    project: String,
    entry: String,
    value: Value,
}

/// One native owner of an admitted project's authoritative records. Values are
/// data, never filesystem or credential authority. This is not a renderer port.
pub struct BankRecordStore {
    content: VaultRoot,
    root: VaultRoot,
    owner: File,
    vault: Uuid,
    project: String,
    entry: String,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Bank record authority changed",
    )
}
fn conflict() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "Bank records changed; refresh before retrying",
    )
}
fn version(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn directory(parent: &VaultRoot, name: &str) -> io::Result<VaultRoot> {
    match parent.mkdir(name, false) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    parent.open_child(name)
}

impl BankRecordStore {
    /// The host supplies an admitted vault capability and a user-selected entry.
    /// No request may supply an ambient absolute path or choose another vault.
    pub fn open(content: &VaultRoot, vault: Uuid, project: &str, entry: &str) -> io::Result<Self> {
        if vault.is_nil()
            || project.is_empty()
            || project.len() > 96
            || !project
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
            || !project.as_bytes()[0].is_ascii_alphanumeric()
            || entry
                .split('/')
                .any(|part| part.starts_with('.') || part.is_empty())
            || entry.chars().any(char::is_control)
            || ![".beancount", ".bean", ".ledger"]
                .iter()
                .any(|suffix| entry.to_ascii_lowercase().ends_with(suffix))
        {
            return Err(invalid("Invalid bank project identity or ledger entry"));
        }
        content.verify_physical_root()?;
        if !content
            .stat(entry)?
            .is_some_and(|file| file.r#type == "file")
        {
            return Err(invalid("Bank projects require an existing ledger entry"));
        }
        let records = directory(&directory(content, ".lapis")?, "beancount")?;
        let root = directory(&records, project)?;
        match root.create_file(LOCK, &b""[..], &WriteOptions::default()) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let owner = root.open_file(LOCK)?.into_std();
        owner.try_lock().map_err(io::Error::from)?;
        let store = Self {
            content: content.try_clone()?,
            root,
            owner,
            vault,
            project: project.into(),
            entry: entry.into(),
        };
        store.read()?;
        Ok(store)
    }

    fn verify(&self) -> io::Result<()> {
        self.content.verify_physical_root()?;
        // Reopen every ancestor from the original vault capability: replacing
        // .lapis or beancount must revoke a previously opened project as well.
        let current = self
            .content
            .open_child(".lapis")?
            .open_child("beancount")?
            .open_child(&self.project)?;
        self.root.verify_physical_root()?;
        if current.physical_identity()? != self.root.physical_identity()? {
            return Err(denied());
        }
        let held = same_file::Handle::from_file(self.owner.try_clone()?)?;
        let now = same_file::Handle::from_file(self.root.open_file(LOCK)?.into_std())?;
        if held != now {
            return Err(denied());
        }
        Ok(())
    }

    fn load(&self) -> io::Result<Option<(Envelope, Vec<u8>)>> {
        self.verify()?;
        let file = match self.root.open_file(STATE) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > MAX_BYTES {
            return Err(invalid("Bank records exceed the 32 MiB bound"));
        }
        let state: Envelope =
            serde_json::from_slice(&bytes).map_err(|_| invalid("Unreadable bank record schema"))?;
        if state.schema != 1
            || state.vault != self.vault
            || state.project != self.project
            || state.entry != self.entry
            || !state.value.is_object()
        {
            return Err(invalid("Bank record identity or schema mismatch"));
        }
        self.verify()?;
        Ok(Some((state, bytes)))
    }

    pub fn read(&self) -> io::Result<Option<BankRecordSnapshot>> {
        Ok(self.load()?.map(|(state, bytes)| BankRecordSnapshot {
            version: version(&bytes),
            value: state.value,
        }))
    }

    /// Compare against the last observed content version. Missing, malformed,
    /// foreign and changed records are never overwritten by an implicit reset.
    pub fn replace(
        &mut self,
        value: Value,
        expected: Option<&str>,
    ) -> io::Result<BankRecordSnapshot> {
        if !value.is_object() {
            return Err(invalid("Bank record payload must be an object"));
        }
        let previous = self.load()?;
        if previous
            .as_ref()
            .map(|(_, bytes)| version(bytes))
            .as_deref()
            != expected
        {
            return Err(conflict());
        }
        let state = Envelope {
            schema: 1,
            vault: self.vault,
            project: self.project.clone(),
            entry: self.entry.clone(),
            value,
        };
        let bytes =
            serde_json::to_vec(&state).map_err(|_| invalid("Bank record serialization failed"))?;
        if bytes.len() > MAX_BYTES {
            return Err(invalid("Bank records exceed the 32 MiB bound"));
        }
        self.verify()?;
        match previous {
            Some((_, original)) => self.root.write_if_unchanged(
                STATE,
                &bytes[..],
                Some(&original),
                &WriteOptions::default(),
            )?,
            None => self
                .root
                .create_file(STATE, &bytes[..], &WriteOptions::default())?,
        }
        self.verify()?;
        Ok(BankRecordSnapshot {
            version: version(&bytes),
            value: state.value,
        })
    }
}
