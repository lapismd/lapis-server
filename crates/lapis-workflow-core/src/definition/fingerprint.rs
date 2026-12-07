use sha2::{Digest, Sha256};

use super::Action;

/// Hashes only what executes, so comments and key order never change approval.
pub(super) fn of(actions: &[Action]) -> String {
    let mut hasher = Sha256::new();
    for action in actions {
        let mut field = |label: &str, value: &str| {
            hasher.update(label.as_bytes());
            hasher.update([0]);
            hasher.update(value.as_bytes());
            hasher.update([0]);
        };
        field("id", &action.id);
        field("kind", action.kind());
        field("run", action.run.as_deref().unwrap_or(""));
        field("cwd", action.cwd.as_deref().unwrap_or(""));
        for (key, value) in &action.env {
            field("env", &format!("{key}={value}"));
        }
        field("timeout", &action.timeout().as_millis().to_string());
        let retry = action.retry.as_ref().map_or(0, |r| r.max);
        field("retry", &retry.to_string());
    }
    format!("{:x}", hasher.finalize())
}
