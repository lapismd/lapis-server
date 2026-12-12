//! Plugin-contributed workflow actions bound to native operations (SRV-WFL-032, SRV-WFL-033).
//!
//! A plugin declares an action id, the operation it runs and typed inputs. The
//! engine never runs plugin code: a declaration is accepted only when the host's
//! native operation registry offers a matching operation.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::validate::{is_slug, owns};

/// Most actions one plugin may declare.
pub const MAX_PLUGIN_ACTIONS: usize = 16;
/// Most actions a vault accepts across all plugins.
pub const MAX_REGISTERED_ACTIONS: usize = 256;
/// Most inputs one action may declare.
pub const MAX_ACTION_INPUTS: usize = 16;
const MAX_TITLE: usize = 128;
const MAX_DESCRIPTION: usize = 1024;
const MAX_INPUT_DESCRIPTION: usize = 512;
/// The reason every declaration is refused on a host without native operations.
pub const NO_OPERATIONS: &str = "this host has no native operations";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionInputType {
    String,
    Number,
    Boolean,
}

impl ActionInputType {
    fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
        }
    }

    /// Whether a JSON Schema `type` keyword admits this input type.
    fn admitted_by(self, json_type: &str) -> bool {
        match self {
            Self::String => json_type == "string",
            Self::Number => json_type == "number" || json_type == "integer",
            Self::Boolean => json_type == "boolean",
        }
    }

    fn matches(self, value: &Value) -> bool {
        match self {
            Self::String => value.is_string(),
            Self::Number => value.is_number(),
            Self::Boolean => value.is_boolean(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionInput {
    #[serde(rename = "type")]
    pub kind: ActionInputType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// One declared plugin action, in the wire shape of the registration port.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionDeclaration {
    pub plugin_id: String,
    pub id: String,
    pub operation: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub input: BTreeMap<String, ActionInput>,
}

/// What the host's native registry says about one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationShape {
    pub version: u32,
    pub write: bool,
    /// JSON Schema `type` keywords by input property.
    pub properties: BTreeMap<String, Vec<String>>,
    pub required: BTreeSet<String>,
}

/// The host's native operations as the engine needs to see them.
pub trait OperationCatalog {
    /// The operation `<plugin>.<operation>`, when the host offers it.
    fn shape(&self, key: &str) -> Option<OperationShape>;
}

/// An accepted action together with what it resolved to.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAction {
    pub declaration: ActionDeclaration,
    /// `<plugin_id>.<operation>`.
    pub operation_key: String,
    pub version: u32,
    pub write: bool,
}

impl ResolvedAction {
    /// What approval must cover: the operation, its contract version and effect.
    pub fn binding(&self) -> String {
        let effect = if self.write { "write" } else { "read" };
        format!("{}@{}:{effect}", self.operation_key, self.version)
    }
}

/// Declarations the engine accepted, and why it refused the rest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActionRegistry {
    accepted: BTreeMap<String, ResolvedAction>,
    refused: BTreeMap<String, String>,
}

fn is_operation_id(text: &str) -> bool {
    let mut bytes = text.bytes();
    text.len() <= 64
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_input_name(text: &str) -> bool {
    let mut chars = text.chars();
    text.len() <= 64
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Checks everything the manifest checks, so a hand-built declaration is held to it.
pub fn validate_action(declaration: &ActionDeclaration) -> Result<(), String> {
    if !is_slug(&declaration.plugin_id) {
        return Err("`plugin_id` must be a lowercase plugin id".into());
    }
    let Some((namespace, name)) = declaration.id.split_once('.') else {
        return Err("`id` must be a namespace and a name joined by a dot".into());
    };
    if !is_slug(namespace) || !is_slug(name) {
        return Err("`id` must be a lowercase namespace and name joined by one dot".into());
    }
    if !owns(&declaration.plugin_id, namespace) {
        return Err(format!(
            "`id` namespace `{namespace}` is not owned by plugin `{}`",
            declaration.plugin_id
        ));
    }
    if !is_operation_id(&declaration.operation) {
        return Err("`operation` must be a lowercase operation id".into());
    }
    if declaration.title.trim().is_empty() || declaration.title.len() > MAX_TITLE {
        return Err(format!("`title` must be 1 to {MAX_TITLE} bytes"));
    }
    if declaration
        .description
        .as_ref()
        .is_some_and(|text| text.len() > MAX_DESCRIPTION)
    {
        return Err(format!(
            "`description` is longer than {MAX_DESCRIPTION} bytes"
        ));
    }
    if declaration.input.len() > MAX_ACTION_INPUTS {
        return Err(format!("`input` has more than {MAX_ACTION_INPUTS} names"));
    }
    for (name, input) in &declaration.input {
        if !is_input_name(name) {
            return Err(format!("input name `{name}` is not a valid input name"));
        }
        if input
            .description
            .as_ref()
            .is_some_and(|text| text.len() > MAX_INPUT_DESCRIPTION)
        {
            return Err(format!(
                "input `{name}` description is longer than {MAX_INPUT_DESCRIPTION} bytes"
            ));
        }
    }
    Ok(())
}

fn resolve(
    declaration: &ActionDeclaration,
    catalog: &dyn OperationCatalog,
) -> Result<ResolvedAction, String> {
    let key = format!("{}.{}", declaration.plugin_id, declaration.operation);
    let shape = catalog
        .shape(&key)
        .ok_or_else(|| format!("operation `{key}` does not exist on this host"))?;
    for (name, input) in &declaration.input {
        let Some(types) = shape.properties.get(name) else {
            return Err(format!("input `{name}` is not an input of `{key}`"));
        };
        if !types.iter().any(|t| input.kind.admitted_by(t)) {
            return Err(format!(
                "input `{name}` is declared {} but `{key}` takes {}",
                input.kind.name(),
                types.join(" or ")
            ));
        }
    }
    for name in &shape.required {
        let declared_required = declaration
            .input
            .get(name)
            .is_some_and(|input| input.required == Some(true));
        if !declared_required {
            return Err(format!(
                "input `{name}` is required by `{key}` and must be declared required"
            ));
        }
    }
    Ok(ResolvedAction {
        declaration: declaration.clone(),
        operation_key: key,
        version: shape.version,
        write: shape.write,
    })
}

impl ActionRegistry {
    /// Validates and resolves `declarations`. Without a `catalog` every
    /// declaration is refused. An id declared more than once is refused for
    /// every declarer, so no plugin silently wins.
    pub fn build(
        declarations: Vec<ActionDeclaration>,
        catalog: Option<&dyn OperationCatalog>,
    ) -> Self {
        let mut registry = Self::default();
        let mut by_id: BTreeMap<String, Vec<ActionDeclaration>> = BTreeMap::new();
        let mut per_plugin: BTreeMap<String, usize> = BTreeMap::new();
        for declaration in declarations {
            let count = per_plugin.entry(declaration.plugin_id.clone()).or_default();
            *count += 1;
            if *count > MAX_PLUGIN_ACTIONS {
                registry.refuse(
                    &declaration.id,
                    format!(
                        "`{}` declares more than {MAX_PLUGIN_ACTIONS} actions",
                        declaration.plugin_id
                    ),
                );
            } else if let Err(reason) = validate_action(&declaration) {
                registry.refuse(&declaration.id, reason);
            } else {
                by_id
                    .entry(declaration.id.clone())
                    .or_default()
                    .push(declaration);
            }
        }
        for (id, mut group) in by_id {
            if group.len() > 1 {
                let owners: Vec<String> = group
                    .iter()
                    .map(|declaration| format!("`{}`", declaration.plugin_id))
                    .collect();
                registry.refuse(
                    &id,
                    format!("declared more than once, by {}", owners.join(" and ")),
                );
            } else if registry.accepted.len() >= MAX_REGISTERED_ACTIONS {
                registry.refuse(&id, format!("more than {MAX_REGISTERED_ACTIONS} actions"));
            } else if let Some(declaration) = group.pop() {
                let resolved = match catalog {
                    Some(catalog) => resolve(&declaration, catalog),
                    None => Err(NO_OPERATIONS.to_string()),
                };
                match resolved {
                    Ok(resolved) => {
                        registry.accepted.insert(id, resolved);
                    }
                    Err(reason) => registry.refuse(&id, reason),
                }
            }
        }
        registry
    }

    pub fn get(&self, id: &str) -> Option<&ResolvedAction> {
        self.accepted.get(id)
    }

    pub fn accepted(&self) -> impl Iterator<Item = &ResolvedAction> {
        self.accepted.values()
    }

    /// Why a declaration was refused, keyed by its id.
    pub fn refused(&self) -> &BTreeMap<String, String> {
        &self.refused
    }

    /// The text a definition problem shows for an action id that cannot be used.
    pub fn problem(&self, id: &str) -> Option<String> {
        if self.accepted.contains_key(id) {
            return None;
        }
        Some(match self.refused.get(id) {
            Some(reason) => format!("plugin action `{id}` was refused: {reason}"),
            None => format!("unknown plugin action `{id}`"),
        })
    }

    /// Checks a step's literal inputs. Strings holding `${{` are checked when
    /// the step runs, once they have a value.
    pub fn check_inputs(&self, id: &str, input: &BTreeMap<String, Value>) -> Result<(), String> {
        let resolved = self
            .get(id)
            .ok_or_else(|| self.problem(id).unwrap_or_default())?;
        let declared = &resolved.declaration.input;
        for (name, value) in input {
            let Some(spec) = declared.get(name) else {
                return Err(format!("unknown input `{name}` for plugin action `{id}`"));
            };
            let templated = value.as_str().is_some_and(|text| text.contains("${{"));
            if !templated && !spec.kind.matches(value) {
                return Err(format!(
                    "input `{name}` of plugin action `{id}` must be a {}",
                    spec.kind.name()
                ));
            }
        }
        for (name, spec) in declared {
            if spec.required == Some(true) && !input.contains_key(name) {
                return Err(format!("plugin action `{id}` needs the input `{name}`"));
            }
        }
        Ok(())
    }

    fn refuse(&mut self, id: &str, reason: String) {
        let reason = match self.refused.get(id) {
            Some(earlier) => format!("{earlier}; {reason}"),
            None => reason,
        };
        self.refused.insert(id.to_string(), reason);
    }
}

/// Coerces rendered inputs to the declared types for the operation call
/// (SRV-WFL-034). A string for a number or boolean must parse strictly.
pub fn coerce_inputs(
    resolved: &ResolvedAction,
    input: &BTreeMap<String, Value>,
) -> Result<Map<String, Value>, String> {
    let declared = &resolved.declaration.input;
    let mut out = Map::new();
    for (name, value) in input {
        let spec = declared
            .get(name)
            .ok_or_else(|| format!("unknown input `{name}`"))?;
        let coerced = match (spec.kind, value) {
            (ActionInputType::Number, Value::String(text)) => parse_number(text)
                .ok_or_else(|| format!("input `{name}` must be a number, not `{text}`"))?,
            (ActionInputType::Boolean, Value::String(text)) => match text.as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => return Err(format!("input `{name}` must be a boolean, not `{text}`")),
            },
            (ActionInputType::String, Value::Null) => {
                return Err(format!("input `{name}` must be a string, not null"));
            }
            (kind, value) if kind.matches(value) => value.clone(),
            (kind, _) => return Err(format!("input `{name}` must be a {}", kind.name())),
        };
        out.insert(name.clone(), coerced);
    }
    for (name, spec) in declared {
        if spec.required == Some(true) && !out.contains_key(name) {
            return Err(format!("the input `{name}` is required"));
        }
    }
    Ok(out)
}

fn parse_number(text: &str) -> Option<Value> {
    if text.trim() != text || text.is_empty() {
        return None;
    }
    if let Ok(integer) = text.parse::<i64>() {
        return Some(Value::from(integer));
    }
    let float = text.parse::<f64>().ok().filter(|f| f.is_finite())?;
    serde_json::Number::from_f64(float).map(Value::Number)
}
