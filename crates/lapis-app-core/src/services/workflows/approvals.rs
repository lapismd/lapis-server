//! Approvals live in host storage, never in the vault (SRV-WFL-010).
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
struct File {
    approved: BTreeMap<String, String>,
}

pub(super) struct Approvals {
    path: PathBuf,
    approved: BTreeMap<String, String>,
}

impl Approvals {
    /// A missing or unreadable file means nothing is approved, which is the safe state.
    pub(super) fn load(path: PathBuf) -> Self {
        let approved = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<File>(&bytes).ok())
            .map(|file| file.approved)
            .unwrap_or_default();
        Self { path, approved }
    }

    pub(super) fn get(&self, workflow: &str) -> Option<&str> {
        self.approved.get(workflow).map(String::as_str)
    }

    pub(super) fn approve(&mut self, workflow: &str, fingerprint: &str) -> std::io::Result<()> {
        let before = self.approved.insert(workflow.into(), fingerprint.into());
        self.save().inspect_err(|_| self.restore(workflow, before))
    }

    pub(super) fn revoke(&mut self, workflow: &str) -> std::io::Result<()> {
        let before = self.approved.remove(workflow);
        self.save().inspect_err(|_| self.restore(workflow, before))
    }

    fn restore(&mut self, workflow: &str, before: Option<String>) {
        match before {
            Some(value) => self.approved.insert(workflow.into(), value),
            None => self.approved.remove(workflow),
        };
    }

    fn save(&self) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&File {
            approved: self.approved.clone(),
        })?;
        super::state::write_atomic(&self.path, &bytes)
    }
}
