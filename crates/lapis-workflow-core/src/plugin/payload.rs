//! Typed payload construction (LN-PLUG-179).

use serde_json::{Map, Value};

use super::diff::lookup;
use super::{FieldType, MAX_PAYLOAD_STRING_BYTES, TriggerDeclaration};

fn cut(text: &str) -> String {
    if text.len() <= MAX_PAYLOAD_STRING_BYTES {
        return text.to_string();
    }
    let mut end = MAX_PAYLOAD_STRING_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

/// Coerces a source value to the declared type, or says why it cannot be.
fn coerce(value: &Value, kind: FieldType) -> Result<Value, String> {
    match (kind, value) {
        (FieldType::String, Value::String(text)) => Ok(Value::String(cut(text))),
        (FieldType::String, Value::Number(number)) => Ok(Value::String(number.to_string())),
        (FieldType::String, Value::Bool(flag)) => Ok(Value::String(flag.to_string())),
        (FieldType::Number, Value::Number(_)) => Ok(value.clone()),
        (FieldType::Number, Value::String(text)) => text
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .ok_or_else(|| "is not a number".to_string()),
        (FieldType::Boolean, Value::Bool(_)) => Ok(value.clone()),
        (FieldType::Boolean, Value::String(text)) => match text.as_str() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err("is not a boolean".into()),
        },
        (_, Value::Null) => Err("is null".into()),
        (_, _) => Err("has the wrong type".into()),
    }
}

/// Builds `event.payload` for one occurrence by copying typed values only.
///
/// Values are data: nothing here expands text, so a value holding `${{ }}` or
/// shell syntax reaches templates as that literal text. An absent or mistyped
/// value is an error and the occurrence is dropped.
pub fn build_payload(
    declaration: &TriggerDeclaration,
    item: &Value,
    document: &Value,
    file: &str,
) -> Result<Map<String, Value>, String> {
    let mut payload = Map::new();
    for (name, field) in &declaration.payload {
        let found = match field.from.split_once('.') {
            Some(("$item", path)) => lookup(item, path).cloned(),
            Some(("$doc", path)) => lookup(document, path).cloned(),
            Some(("$file", "path")) => Some(Value::String(file.to_string())),
            Some(("$file", "name")) => Some(Value::String(
                file.rsplit('/').next().unwrap_or(file).to_string(),
            )),
            _ => None,
        };
        let value = found.ok_or_else(|| format!("payload `{name}`: `{}` is absent", field.from))?;
        let typed = coerce(&value, field.kind)
            .map_err(|reason| format!("payload `{name}`: `{}` {reason}", field.from))?;
        payload.insert(name.clone(), typed);
    }
    Ok(payload)
}
