use super::records::{LedgerRecords, MAX_RECORD_BYTES, MAX_RECORDS, RECORD_SCHEMA};
use super::{invalid, ledger_identity};
use crate::services::{Error, Result};
use crate::vault::{VaultRoot, WriteOptions};
use lapis_app_protocol::ErrorCode;
use std::io;

const ROOT: &str = ".lapis/beancount";

pub(super) struct Loaded {
    pub records: LedgerRecords,
    pub bytes: Option<Vec<u8>>,
}

fn ensure_directory(root: &VaultRoot) -> Result<()> {
    root.verify_physical_root()?;
    for path in [".lapis", ROOT] {
        match root.mkdir(path, false) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if root
                    .stat(path)?
                    .is_none_or(|entry| entry.r#type != "folder")
                {
                    return Err(Error::new(
                        ErrorCode::InvalidRequest,
                        "Beancount storage path is unavailable",
                    ));
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

pub(super) fn record_path(ledger_path: &str) -> String {
    format!("{ROOT}/{}.json", ledger_identity(ledger_path))
}

pub(super) fn load(root: &VaultRoot, ledger_path: &str) -> Result<Loaded> {
    root.verify_physical_root()?;
    match root.stat(ledger_path)? {
        Some(entry) if entry.r#type == "file" => {}
        Some(_) => {
            return Err(Error::new(
                ErrorCode::InvalidRequest,
                "Beancount ledger must be a file",
            ));
        }
        None => {
            return Err(Error::new(
                ErrorCode::NotFound,
                "Beancount ledger is missing",
            ));
        }
    }
    let path = record_path(ledger_path);
    let bytes = match root.read(&path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let records = match &bytes {
        Some(bytes) if bytes.len() <= MAX_RECORD_BYTES => {
            serde_json::from_slice(bytes).map_err(|_| invalid("Invalid Beancount record"))?
        }
        Some(_) => return Err(invalid("Beancount record exceeds its bound")),
        None => LedgerRecords::empty(ledger_path),
    };
    if records.schema_version != RECORD_SCHEMA
        || records.ledger_path != ledger_path
        || records.requests.len() > MAX_RECORDS
    {
        return Err(invalid("Invalid Beancount record"));
    }
    Ok(Loaded { records, bytes })
}

pub(super) fn publish(root: &VaultRoot, loaded: &Loaded, next: &LedgerRecords) -> Result<()> {
    if next.revision != loaded.records.revision.saturating_add(1)
        || next.ledger_path != loaded.records.ledger_path
        || next.requests.len() > MAX_RECORDS
    {
        return Err(invalid("Invalid Beancount record revision"));
    }
    let bytes = serde_json::to_vec_pretty(next).map_err(|_| invalid("Invalid Beancount record"))?;
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(invalid("Beancount record exceeds its bound"));
    }
    ensure_directory(root)?;
    root.write_if_unchanged(
        &record_path(&next.ledger_path),
        bytes.as_slice(),
        loaded.bytes.as_deref(),
        &WriteOptions::default(),
    )?;
    Ok(())
}
