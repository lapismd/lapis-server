//! Plugin-contributed declarative triggers (LN-PLUG-174, LN-PLUG-176 to LN-PLUG-180).
//!
//! A plugin declares a sidecar glob, a closed JSON difference rule and a typed
//! payload. Nothing here runs plugin code: declarations are validated, the
//! rules are evaluated over parsed JSON and payloads are built by copying
//! typed values.

mod action;
mod diff;
mod glob;
mod payload;
mod registry;
mod validate;

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub use action::{
    ActionDeclaration, ActionInput, ActionInputType, ActionRegistry, MAX_ACTION_INPUTS,
    MAX_PLUGIN_ACTIONS, MAX_REGISTERED_ACTIONS, NO_OPERATIONS, OperationCatalog, OperationShape,
    ResolvedAction, coerce_inputs, validate_action,
};
pub use diff::{Diff, diff};
pub use glob::SourceGlob;
pub use payload::build_payload;
pub use registry::Registry;
pub use validate::validate;

/// Most triggers one plugin may declare.
pub const MAX_PLUGIN_TRIGGERS: usize = 16;
/// Most triggers a vault accepts across all plugins.
pub const MAX_REGISTERED_TRIGGERS: usize = 256;
/// Most payload fields a trigger may declare.
pub const MAX_PAYLOAD_FIELDS: usize = 16;
/// Longest glob accepted.
pub const MAX_GLOB_BYTES: usize = 256;
/// Most occurrences one document change may raise.
pub const MAX_OCCURRENCES: usize = 20;
/// Longest string a payload value keeps; longer values are cut at a character.
pub const MAX_PAYLOAD_STRING_BYTES: usize = 2048;

/// A scalar a `field-changed` filter compares against; `null` is a scalar.
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Value>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => Ok(Some(value)),
        _ => Err(serde::de::Error::custom(
            "must be a string, number, boolean or null",
        )),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub glob: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Rule {
    ArrayItemAdded {
        path: String,
        key: String,
    },
    ArrayItemRemoved {
        path: String,
        key: String,
    },
    FieldChanged {
        path: String,
        key: String,
        field: String,
        #[serde(
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )]
        from: Option<Value>,
        #[serde(
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )]
        to: Option<Value>,
    },
}

impl Rule {
    pub fn path(&self) -> &str {
        match self {
            Self::ArrayItemAdded { path, .. }
            | Self::ArrayItemRemoved { path, .. }
            | Self::FieldChanged { path, .. } => path,
        }
    }

    pub fn key(&self) -> &str {
        match self {
            Self::ArrayItemAdded { key, .. }
            | Self::ArrayItemRemoved { key, .. }
            | Self::FieldChanged { key, .. } => key,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    String,
    Number,
    Boolean,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayloadField {
    pub from: String,
    #[serde(rename = "type")]
    pub kind: FieldType,
}

/// One declared plugin trigger, in the wire shape of the registration port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerDeclaration {
    pub plugin_id: String,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub source: Source,
    pub rule: Rule,
    pub payload: BTreeMap<String, PayloadField>,
}

impl TriggerDeclaration {
    /// The namespace of a valid id: the part before its dot.
    pub fn namespace(&self) -> &str {
        self.id
            .split_once('.')
            .map_or("", |(namespace, _)| namespace)
    }
}
