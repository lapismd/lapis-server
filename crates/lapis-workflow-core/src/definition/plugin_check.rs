//! Definition problems that depend on what the host registered (LN-PLUG-182, SRV-WFL-035).

use std::collections::BTreeMap;

use serde_json::Value;

use super::{Action, Definition, Trigger};
use crate::plugin::{ActionRegistry, Registry};

/// The plugin action a step names and the inputs it supplies, in either form.
fn named(action: &Action) -> Option<(String, BTreeMap<String, Value>)> {
    if let Some(plugin) = &action.plugin_action {
        return Some((plugin.action.clone(), plugin.input.clone()));
    }
    if action.uses.as_deref() == Some("plugin-action") {
        let id = action
            .with
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let input = action
            .with
            .get("input")
            .and_then(Value::as_object)
            .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        return Some((id, input));
    }
    None
}

/// Refuses a definition that names a plugin trigger or action this host does
/// not know, or gives an action inputs that cannot be valid. Literal inputs are
/// checked here; templated ones are checked when the step runs.
pub fn check_plugins(
    definition: &Definition,
    triggers: &Registry,
    actions: &ActionRegistry,
) -> Result<(), String> {
    for trigger in &definition.on {
        if let Trigger::Plugin(plugin) = trigger
            && let Some(problem) = triggers.problem(&plugin.trigger)
        {
            return Err(problem);
        }
    }
    for action in &definition.actions {
        let Some((id, input)) = named(action) else {
            continue;
        };
        if let Some(problem) = actions.problem(&id) {
            return Err(format!("action `{}`: {problem}", action.id));
        }
        actions
            .check_inputs(&id, &input)
            .map_err(|problem| format!("action `{}`: {problem}", action.id))?;
    }
    Ok(())
}

impl Action {
    /// The plugin action this step runs and its inputs, in either spelling.
    pub fn plugin_action_call(&self) -> Option<(String, BTreeMap<String, Value>)> {
        named(self)
    }

    /// The plugin action id this step runs, in either spelling.
    pub fn plugin_action_id(&self) -> Option<String> {
        named(self).map(|(id, _)| id)
    }
}
