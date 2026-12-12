//! Turns occurrences into runs (SRV-WFL-030).
use lapis_workflow_core::definition::Trigger;
use lapis_workflow_core::expr::{Limits, evaluate_condition};
use lapis_workflow_core::plugin::{TriggerDeclaration, build_payload};
use lapis_workflow_core::render::scope_for;
use lapis_workflow_core::run::{ChainDecision, OwnWrite, TriggerEvent, decide_chain};
use serde_json::{Value, json};

use super::super::plugin_rate::Admission;
use super::super::run_windows::attribute;
use super::observer::Observer;

/// Trigger errors kept for inspection, newest last.
pub(in crate::services::workflows) const MAX_ERRORS: usize = 100;

fn event(declaration: &TriggerDeclaration, file: &str, payload: Value) -> TriggerEvent {
    let fields = json!({
        "trigger": declaration.id,
        "plugin_id": declaration.plugin_id,
        "path": file,
        "payload": payload,
    });
    TriggerEvent::with_payload("plugin", fields).unwrap_or_else(|_| TriggerEvent {
        kind: "plugin".into(),
        payload: json!({ "trigger": declaration.id, "path": file }),
    })
}

impl Observer {
    /// Records a trigger error against every enabled workflow that listens, so
    /// it is never silent, and keeps the latest few for inspection.
    pub(super) fn record_error(&self, declaration: &TriggerDeclaration, file: &str, message: &str) {
        {
            let mut errors = self.core.plugin_errors();
            errors.push_back((
                declaration.id.clone(),
                file.to_string(),
                message.to_string(),
            ));
            while errors.len() > MAX_ERRORS {
                errors.pop_front();
            }
        }
        let active = self.core.active();
        for item in active.iter() {
            if listens(&item.definition.on, &declaration.id).is_some() {
                let reason = format!(
                    "plugin trigger `{}` failed for `{file}`: {message}",
                    declaration.id
                );
                let event = event(declaration, file, Value::Null);
                self.core.record_skip(&item.definition, event, &reason);
            }
        }
    }

    /// Starts a run for every workflow listening to this occurrence.
    pub(super) fn raise(
        &self,
        declaration: &TriggerDeclaration,
        file: &str,
        item: &Value,
        document: &Value,
        own: &Attribution,
    ) {
        let payload = match build_payload(declaration, item, document, file) {
            Ok(payload) => Value::Object(payload),
            Err(message) => {
                self.record_error(declaration, file, &message);
                return;
            }
        };
        let vault = self.core.vault_value();
        let active = self.core.active();
        for listener in active.iter() {
            let definition = &listener.definition;
            let Some(plugin) = listens(&definition.on, &declaration.id) else {
                continue;
            };
            let base = event(declaration, file, payload.clone());
            let depth = match decide_chain(
                own.for_workflow(&definition.name).as_ref(),
                &definition.name,
                plugin.include_own_writes,
            ) {
                ChainDecision::Run { chain_depth } => chain_depth,
                ChainDecision::IgnoreOwnWrite => continue,
                limit @ ChainDecision::DepthLimit { .. } => {
                    let reason = limit.reason().unwrap_or_default();
                    self.core.record_skip(definition, base, &reason);
                    continue;
                }
            };
            let event = base.with_chain_depth(depth);
            if let Some(condition) = &plugin.condition {
                let scope = scope_for(&definition.name, "", &event, &vault);
                match evaluate_condition(condition, &scope, &Limits::default()) {
                    Ok(true) => {}
                    Ok(false) => {
                        let reason = format!("condition not met: `where {condition}`");
                        self.core.record_skip(definition, event, &reason);
                        continue;
                    }
                    Err(error) => {
                        let reason = format!("`where {condition}` failed: {error}");
                        self.core.record_skip(definition, event, &reason);
                        continue;
                    }
                }
            }
            if let Admission::Refused { first } = self
                .core
                .plugin_rate
                .admit(&definition.name, &declaration.id)
            {
                if first {
                    let reason = format!(
                        "plugin trigger rate limit: `{}` already started {} runs of this workflow in {}s",
                        declaration.id,
                        self.core.plugin_rate.limit(),
                        self.core.plugin_rate.window().as_secs()
                    );
                    self.core.record_skip(definition, event, &reason);
                }
                continue;
            }
            self.core.start_triggered(definition, event);
        }
    }
}

/// Who may have written a changed file: an exact content match from a note
/// writer, and runs in flight when it was first seen (SRV-WFL-032).
#[derive(Default)]
pub(super) struct Attribution {
    pub exact: Option<OwnWrite>,
    pub windows: Vec<OwnWrite>,
}

impl Attribution {
    fn for_workflow(&self, workflow: &str) -> Option<OwnWrite> {
        attribute(workflow, self.exact.as_ref(), &self.windows)
    }
}

/// The plugin trigger of `on` that names `id`, if any.
fn listens<'a>(
    on: &'a [Trigger],
    id: &str,
) -> Option<&'a lapis_workflow_core::definition::PluginTrigger> {
    on.iter().find_map(|trigger| match trigger {
        Trigger::Plugin(plugin) if plugin.trigger == id => Some(plugin),
        _ => None,
    })
}
