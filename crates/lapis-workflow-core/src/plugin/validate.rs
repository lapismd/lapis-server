//! Declaration validation (LN-PLUG-176 to LN-PLUG-179).

use super::{MAX_PAYLOAD_FIELDS, Rule, SourceGlob, TriggerDeclaration};

const MAX_NAME: usize = 64;
const MAX_TITLE: usize = 120;
const MAX_DESCRIPTION: usize = 512;
const MAX_SCALAR_BYTES: usize = 256;
const MAX_SEGMENTS: usize = 8;

pub(super) fn is_slug(text: &str) -> bool {
    let mut chars = text.chars();
    text.len() <= MAX_NAME
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// One object member name: letters, digits, `_` and `-`, not starting with a digit.
fn is_member(text: &str) -> bool {
    let mut chars = text.chars();
    text.len() <= MAX_NAME
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// A dotted object path of member names.
pub(super) fn is_dotted(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() <= MAX_SEGMENTS && parts.iter().all(|part| is_member(part))
}

/// A dotted array location ending in `[]`; `[]` alone is a top-level array.
pub(super) fn array_path(text: &str) -> Option<&str> {
    let location = text.strip_suffix("[]")?;
    (location.is_empty() || is_dotted(location)).then_some(location)
}

fn is_camel(text: &str) -> bool {
    let mut chars = text.chars();
    text.len() <= MAX_NAME
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_alphanumeric())
}

/// The namespaces a plugin id may own: itself, and itself without `lapis-`.
pub(super) fn owns(plugin_id: &str, namespace: &str) -> bool {
    namespace == plugin_id || plugin_id.strip_prefix("lapis-") == Some(namespace)
}

fn scalar(value: &Option<serde_json::Value>, label: &str) -> Result<(), String> {
    match value {
        Some(serde_json::Value::String(text)) if text.len() > MAX_SCALAR_BYTES => Err(format!(
            "`rule.{label}` is longer than {MAX_SCALAR_BYTES} bytes"
        )),
        _ => Ok(()),
    }
}

fn rule(rule: &Rule) -> Result<(), String> {
    if array_path(rule.path()).is_none() {
        return Err("`rule.path` must be a dotted array location ending in `[]`".into());
    }
    if !is_member(rule.key()) {
        return Err("`rule.key` must name one item field".into());
    }
    if let Rule::FieldChanged {
        field, from, to, ..
    } = rule
    {
        if !is_dotted(field) {
            return Err("`rule.field` must be a dotted field path".into());
        }
        scalar(from, "from")?;
        scalar(to, "to")?;
    }
    Ok(())
}

fn source(from: &str) -> bool {
    match from.split_once('.') {
        Some(("$item" | "$doc", path)) => is_dotted(path),
        Some(("$file", "path" | "name")) => true,
        _ => false,
    }
}

/// Checks everything the manifest checks, so a hand-built declaration is held to it.
pub fn validate(declaration: &TriggerDeclaration) -> Result<(), String> {
    let plugin = &declaration.plugin_id;
    if !is_slug(plugin) {
        return Err("`plugin_id` must be a lowercase plugin id".into());
    }
    let Some((namespace, name)) = declaration.id.split_once('.') else {
        return Err("`id` must be a namespace and a name joined by a dot".into());
    };
    if !is_slug(namespace) || !is_slug(name) {
        return Err("`id` must be a lowercase namespace and name joined by one dot".into());
    }
    if !owns(plugin, namespace) {
        return Err(format!(
            "`id` namespace `{namespace}` is not owned by plugin `{plugin}`"
        ));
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
    SourceGlob::new(&declaration.source.glob, namespace)?;
    rule(&declaration.rule)?;
    if declaration.payload.len() > MAX_PAYLOAD_FIELDS {
        return Err(format!(
            "`payload` has more than {MAX_PAYLOAD_FIELDS} fields"
        ));
    }
    for (name, field) in &declaration.payload {
        if !is_camel(name) {
            return Err(format!("payload name `{name}` must be camel case"));
        }
        if !source(&field.from) {
            return Err(format!(
                "payload `{name}` has an invalid `from` (use `$item.path`, `$doc.path`, `$file.path` or `$file.name`)"
            ));
        }
    }
    Ok(())
}
