//! Parse-time validation of `uses` actions (SRV-WFL-013).

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use super::DurationSpec;

/// Longest a `delay` action may wait (SRV-WFL-016).
pub const MAX_DELAY: Duration = Duration::from_secs(86_400);

type With = BTreeMap<String, Value>;

/// Checks one `uses` kind's `with` map without executing anything.
pub type UsesValidator = fn(&With) -> Result<(), String>;

/// Validators by `uses` kind. A kind with none registered is rejected.
#[derive(Clone)]
pub struct UsesValidators {
    kinds: BTreeMap<String, UsesValidator>,
}

impl Default for UsesValidators {
    /// The kinds this crate ships executors for.
    fn default() -> Self {
        let mut validators = Self {
            kinds: BTreeMap::new(),
        };
        validators.register("command", command);
        validators.register("delay", delay);
        validators.register("webhook", webhook);
        validators.register("set-metadata", set_metadata);
        validators.register("plugin-action", plugin_action);
        validators
    }
}

impl UsesValidators {
    pub fn register(&mut self, kind: &str, validator: UsesValidator) {
        self.kinds.insert(kind.to_string(), validator);
    }

    pub fn validate(&self, kind: &str, with: &With) -> Result<(), String> {
        match self.kinds.get(kind) {
            Some(validator) => validator(with),
            None => Err(format!("unknown `uses` kind `{kind}`")),
        }
    }
}

fn only_keys(with: &With, allowed: &[&str]) -> Result<(), String> {
    match with.keys().find(|key| !allowed.contains(&key.as_str())) {
        Some(key) => Err(format!("unknown `with` key `{key}`")),
        None => Ok(()),
    }
}

fn is_template(text: &str) -> bool {
    text.contains("${{")
}

fn command(with: &With) -> Result<(), String> {
    only_keys(with, &["run"])?;
    match with.get("run") {
        Some(Value::String(run)) if !run.trim().is_empty() => Ok(()),
        _ => Err("`command` needs a non-empty string `with.run`".into()),
    }
}

fn delay(with: &With) -> Result<(), String> {
    only_keys(with, &["duration"])?;
    let text = match with.get("duration") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => return Err("`delay` needs `with.duration`".into()),
    };
    if is_template(&text) {
        // Rendered values are checked again when the delay runs.
        return Ok(());
    }
    let duration = DurationSpec::parse_str(&text)?;
    if duration.is_zero() {
        return Err("`with.duration` must be greater than zero".into());
    }
    if duration > MAX_DELAY {
        return Err("`with.duration` must not exceed 1d".into());
    }
    Ok(())
}

fn webhook(with: &With) -> Result<(), String> {
    only_keys(with, &["url", "method", "headers", "body", "expect"])?;
    if !matches!(with.get("url"), Some(Value::String(url)) if !url.trim().is_empty()) {
        return Err("`webhook` needs a string `with.url`".into());
    }
    if let Some(method) = with.get("method") {
        let Value::String(method) = method else {
            return Err("`with.method` must be a string".into());
        };
        let known = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"];
        if !is_template(method) && !known.contains(&method.to_ascii_uppercase().as_str()) {
            return Err(format!("unsupported `with.method` `{method}`"));
        }
    }
    if let Some(headers) = with.get("headers")
        && !headers
            .as_object()
            .is_some_and(|map| map.values().all(Value::is_string))
    {
        return Err("`with.headers` must map names to strings".into());
    }
    if let Some(expect) = with.get("expect") {
        let valid = |value: &Value| value.as_u64().is_some_and(|n| (100..600).contains(&n));
        let ok = match expect {
            Value::Array(items) => !items.is_empty() && items.iter().all(valid),
            other => valid(other),
        };
        if !ok {
            return Err("`with.expect` must be a status or a list of statuses".into());
        }
    }
    Ok(())
}

fn set_metadata(with: &With) -> Result<(), String> {
    only_keys(with, &["path", "set", "remove", "only_if_missing"])?;
    if with.get("path").is_some_and(|path| !path.is_string()) {
        return Err("`with.path` must be a string".into());
    }
    let set = with.get("set");
    if set.is_some_and(|set| !set.is_object()) {
        return Err("`with.set` must be a map".into());
    }
    let remove = with.get("remove");
    if remove.is_some_and(|r| !r.as_array().is_some_and(|a| a.iter().all(Value::is_string))) {
        return Err("`with.remove` must be a list of property names".into());
    }
    if with.get("only_if_missing").is_some_and(|v| !v.is_boolean()) {
        return Err("`with.only_if_missing` must be a boolean".into());
    }
    if set.is_none() && remove.is_none() {
        return Err("`set-metadata` needs `with.set` or `with.remove`".into());
    }
    Ok(())
}

/// `uses: plugin-action` with `with: { action, input? }` (LN-PLUG-182).
fn plugin_action(with: &With) -> Result<(), String> {
    only_keys(with, &["action", "input"])?;
    match with.get("action").and_then(Value::as_str) {
        Some(id) if id.contains('.') && !id.trim().is_empty() => {}
        _ => return Err("`with.action` must be a plugin action id".into()),
    }
    if with.get("input").is_some_and(|input| !input.is_object()) {
        return Err("`with.input` must be a map".into());
    }
    Ok(())
}
