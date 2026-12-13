use serde_json::Value;
use sha2::{Digest, Sha256};

use super::Definition;

/// Hashes only what executes, so comments and key order never change approval.
///
/// Template text (`${{ … }}`) is hashed as written, never as rendered, so one
/// definition has one fingerprint for every event (SRV-WFL-015). `when` and
/// `with` and plugin bindings are added only when present, leaving older fingerprints stable.
pub(super) fn of(definition: &Definition, binding: &dyn Fn(&str) -> Option<String>) -> String {
    let mut hasher = Sha256::new();
    let mut field = |label: &str, value: &str| {
        hasher.update(label.as_bytes());
        hasher.update([0]);
        hasher.update(value.as_bytes());
        hasher.update([0]);
    };
    for condition in &definition.when {
        field("when", condition);
    }
    for action in &definition.actions {
        field("id", &action.id);
        field("kind", action.kind());
        field("run", action.run.as_deref().unwrap_or(""));
        field("cwd", action.cwd.as_deref().unwrap_or(""));
        for (key, value) in &action.env {
            field("env", &format!("{key}={value}"));
        }
        for (key, value) in &action.with {
            field("with", &format!("{key}={}", canonical(value)));
        }
        if let Some(plugin) = &action.plugin_action {
            field("plugin-action", &plugin.action);
            for (key, value) in &plugin.input {
                field("plugin-input", &format!("{key}={}", canonical(value)));
            }
        }
        if let Some(id) = action.plugin_action_id()
            && let Some(binding) = binding(&id)
        {
            field("plugin-binding", &format!("{id}={binding}"));
        }
        field("timeout", &action.timeout().as_millis().to_string());
        let retry = action.retry.as_ref().map_or(0, |r| r.max);
        field("retry", &retry.to_string());
    }
    format!("{:x}", hasher.finalize())
}

/// JSON with object keys sorted, independent of any map ordering feature.
fn canonical(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|key| format!("{}:{}", Value::String(key.clone()), canonical(&map[key])))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", parts.join(","))
        }
        other => other.to_string(),
    }
}
