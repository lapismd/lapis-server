//! Definition problems that depend on what the host registered (LN-PLUG-182).

use super::{Definition, Trigger};
use crate::plugin::Registry;

/// Refuses a definition that names a plugin trigger or action this host does
/// not know. The host registers no plugin actions, so any `plugin-action` is
/// unknown rather than silently skipped or failed at run time.
pub fn check_plugins(definition: &Definition, registry: &Registry) -> Result<(), String> {
    for trigger in &definition.on {
        if let Trigger::Plugin(plugin) = trigger
            && let Some(problem) = registry.problem(&plugin.trigger)
        {
            return Err(problem);
        }
    }
    for action in &definition.actions {
        if action.uses.as_deref() == Some("plugin-action") {
            let id = action
                .with
                .get("action")
                .and_then(|a| a.as_str())
                .unwrap_or_default();
            return Err(format!(
                "action `{}`: unknown plugin action `{id}`; this host does not run plugin actions",
                action.id
            ));
        }
        if let Some(plugin) = &action.plugin_action {
            return Err(format!(
                "action `{}`: unknown plugin action `{}`; this host does not run plugin actions",
                action.id, plugin.action
            ));
        }
    }
    Ok(())
}
