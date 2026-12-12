//! Typed workflow definitions (SRV-WFL-002).

mod duration;
mod fingerprint;
mod parse;
mod plugin_check;
mod trigger;
mod uses;
mod validate;

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub use duration::DurationSpec;
pub use parse::{ParseError, parse_definition, parse_definition_with};
pub use plugin_check::check_plugins;
pub use trigger::{
    NoteEvent, NoteMatches, NoteTrigger, PluginTrigger, QueryKind, QueryMode, QueryTrigger,
    ScheduleTrigger, Trigger,
};
pub use uses::{MAX_DELAY, UsesValidator, UsesValidators};

/// Default time an action may run before it is terminated.
pub const DEFAULT_ACTION_TIMEOUT: Duration = Duration::from_secs(300);

/// One workflow file: triggers, optional conditions and ordered actions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    pub on: Vec<Trigger>,
    /// Condition expressions (SRV-WFL-014); every one must hold for the run to start.
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default)]
    pub concurrency: Option<Concurrency>,
    pub actions: Vec<Action>,
}

fn default_enabled() -> bool {
    true
}

impl Definition {
    /// Stable digest of the executable text, used for approval (LN-PLUG-160).
    pub fn fingerprint(&self) -> String {
        fingerprint::of(self, &|_| None)
    }

    /// The fingerprint approval is bound to when plugin actions are resolved:
    /// `binding` yields the resolved operation, version and effect for an
    /// action id, so a changed operation contract changes the fingerprint.
    pub fn fingerprint_with(&self, binding: &dyn Fn(&str) -> Option<String>) -> String {
        fingerprint::of(self, binding)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConcurrencyPolicy {
    #[default]
    Skip,
    Queue,
    CancelPrevious,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Concurrency {
    pub group: Option<String>,
    #[serde(default)]
    pub policy: ConcurrencyPolicy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retry {
    pub max: u32,
    pub backoff: Option<DurationSpec>,
}

/// `plugin-action: { action: "<id>", input: { … } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginAction {
    pub action: String,
    /// Named inputs; string values may hold `${{ }}` templates.
    #[serde(default)]
    pub input: BTreeMap<String, serde_json::Value>,
}

/// One ordered step. `run` selects the command executor; `uses` names another;
/// `plugin-action` names a plugin-contributed operation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub run: Option<String>,
    pub uses: Option<String>,
    /// A plugin-contributed action (LN-PLUG-182, SRV-WFL-036).
    #[serde(default, rename = "plugin-action")]
    pub plugin_action: Option<PluginAction>,
    /// Inputs for the `uses` executor; string values may hold `${{ }}` templates.
    #[serde(default)]
    pub with: BTreeMap<String, serde_json::Value>,
    pub cwd: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub timeout: Option<DurationSpec>,
    pub retry: Option<Retry>,
}

impl Action {
    /// Executor kind that runs this action.
    pub fn kind(&self) -> &str {
        if self.plugin_action.is_some() {
            return "plugin-action";
        }
        self.uses.as_deref().unwrap_or("command")
    }

    pub fn timeout(&self) -> Duration {
        self.timeout.map_or(DEFAULT_ACTION_TIMEOUT, |t| t.0)
    }
}
