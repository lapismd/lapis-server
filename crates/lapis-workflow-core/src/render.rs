//! Builds the expression scope and renders an action's templates (SRV-WFL-015).

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::definition::Action;
use crate::expr::{ErrorKind, ExprError, Limits, Scope, display};
use crate::run::TriggerEvent;
use crate::template::{Quote, Template, render_json};

const MAX_ENV_VARS: usize = 64;
const MAX_ENV_VALUE_BYTES: usize = 4096;
const MAX_ENV_DEPTH: usize = 3;
const OPEN: &str = "${{";

/// What `event`, `vault` and `run` mean for one run.
pub fn scope_for(workflow: &str, run_id: &str, event: &TriggerEvent, vault: &Value) -> Scope {
    let mut fields = match &event.payload {
        Value::Object(map) => map.clone(),
        Value::Null => Map::new(),
        other => Map::from_iter([("payload".to_string(), other.clone())]),
    };
    fields.insert("kind".into(), Value::String(event.kind.clone()));
    let run = serde_json::json!({ "id": run_id, "workflow": workflow, "trigger": event.kind });
    Scope {
        event: Value::Object(fields),
        vault: vault.clone(),
        run,
    }
}

/// Exports event fields as `LAPIS_EVENT_*`, bounded in count and size.
pub fn event_env(event: &Value) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    flatten("LAPIS_EVENT", event, 0, &mut env);
    env
}

fn name_part(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn bounded(text: String) -> String {
    if text.len() <= MAX_ENV_VALUE_BYTES {
        return text;
    }
    let mut cut = MAX_ENV_VALUE_BYTES;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text[..cut].to_string()
}

fn flatten(prefix: &str, value: &Value, depth: usize, env: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) if depth < MAX_ENV_DEPTH => {
            for (key, item) in map {
                flatten(
                    &format!("{prefix}_{}", name_part(key)),
                    item,
                    depth + 1,
                    env,
                );
            }
        }
        Value::Null => {}
        other if env.len() < MAX_ENV_VARS => {
            env.insert(prefix.to_string(), bounded(display(other)));
        }
        _ => {}
    }
}

fn quoted(text: &str, scope: &Scope, limits: &Limits) -> Result<String, ExprError> {
    if !text.contains(OPEN) {
        return Ok(text.to_string());
    }
    Template::parse(text)?.render(scope, limits, Quote::Shell)
}

fn plain(text: &str, scope: &Scope, limits: &Limits) -> Result<String, ExprError> {
    if !text.contains(OPEN) {
        return Ok(text.to_string());
    }
    Template::parse(text)?.render(scope, limits, Quote::Plain)
}

/// A copy of `action` with every template expanded.
///
/// `run` and `env` values are shell quoted per substitution; `with` and `cwd`
/// are plain. Any failing expression stops the action before it executes.
pub fn render_action(action: &Action, scope: &Scope, limits: &Limits) -> Result<Action, ExprError> {
    let mut rendered = action.clone();
    if let Some(run) = &action.run {
        rendered.run = Some(quoted(run, scope, limits)?);
    }
    if let Some(cwd) = &action.cwd {
        rendered.cwd = Some(plain(cwd, scope, limits)?);
    }
    for (key, value) in &action.env {
        rendered
            .env
            .insert(key.clone(), quoted(value, scope, limits)?);
    }
    for (key, value) in &action.with {
        rendered
            .with
            .insert(key.clone(), render_json(value, scope, limits)?);
    }
    if let Some(plugin) = &action.plugin_action {
        let input = &mut rendered
            .plugin_action
            .as_mut()
            .expect("cloned from the same action")
            .input;
        for (key, value) in &plugin.input {
            input.insert(key.clone(), render_json(value, scope, limits)?);
        }
    }
    if action.uses.as_deref() == Some("command") {
        let Some(Value::String(run)) = action.with.get("run") else {
            return Err(ExprError::new(
                ErrorKind::Eval,
                "`command` needs `with.run`",
            ));
        };
        rendered.run = Some(quoted(run, scope, limits)?);
    }
    Ok(rendered)
}
