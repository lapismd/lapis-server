//! The closed JSON difference rules (LN-PLUG-178).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use super::{MAX_OCCURRENCES, Rule};

/// What a rule found between two documents.
#[derive(Debug, Default, PartialEq)]
pub struct Diff {
    /// One item per occurrence: the new item, or the previous one for a removal.
    pub occurrences: Vec<Value>,
    /// Items and keys that were skipped, and anything that cut the result short.
    pub errors: Vec<String>,
}

/// The value at a dotted object path.
pub(super) fn lookup<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(value, |current, segment| current.as_object()?.get(segment))
}

/// Items keyed by the typed JSON text of their `key`, in document order.
struct Index<'a> {
    items: Vec<(String, &'a Value)>,
    errors: Vec<String>,
}

fn index<'a>(document: &'a Value, path: &str, key: &str) -> Index<'a> {
    let location = path.strip_suffix("[]").unwrap_or(path);
    let array = if location.is_empty() {
        Some(document)
    } else {
        lookup(document, location)
    };
    let mut result = Index {
        items: Vec::new(),
        errors: Vec::new(),
    };
    let items = match array {
        None | Some(Value::Null) => return result,
        Some(Value::Array(items)) => items,
        Some(_) => {
            result.errors.push(format!("`{path}` is not an array"));
            return result;
        }
    };
    let mut seen = BTreeSet::new();
    let mut duplicated = BTreeSet::new();
    let mut keyed = Vec::new();
    for (position, item) in items.iter().enumerate() {
        match item.get(key) {
            Some(Value::String(_) | Value::Number(_) | Value::Bool(_)) => {
                let text = item[key].to_string();
                if !seen.insert(text.clone()) {
                    duplicated.insert(text.clone());
                }
                keyed.push((text, item));
            }
            _ => result
                .errors
                .push(format!("item {position} of `{path}` has no scalar `{key}`")),
        }
    }
    for text in &duplicated {
        result
            .errors
            .push(format!("duplicate `{key}` {text} in `{path}`; skipped"));
    }
    result.items = keyed
        .into_iter()
        .filter(|(text, _)| !duplicated.contains(text))
        .collect();
    result
}

fn same_scalar(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => left == right,
    }
}

fn field<'a>(item: &'a Value, path: &str) -> &'a Value {
    lookup(item, path).unwrap_or(&Value::Null)
}

/// Compares the last seen document, if any, with the current one. An absent
/// previous document is empty, so a new file raises every added item.
pub fn diff(rule: &Rule, previous: Option<&Value>, current: &Value) -> Diff {
    let (path, key) = (rule.path(), rule.key());
    let now = index(current, path, key);
    let before = previous.map_or_else(
        || Index {
            items: Vec::new(),
            errors: Vec::new(),
        },
        |document| index(document, path, key),
    );
    let known: BTreeMap<&str, &Value> =
        before.items.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let present: BTreeMap<&str, &Value> = now.items.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let mut found: Vec<Value> = match rule {
        Rule::ArrayItemAdded { .. } => now
            .items
            .iter()
            .filter(|(text, _)| !known.contains_key(text.as_str()))
            .map(|(_, item)| (*item).clone())
            .collect(),
        Rule::ArrayItemRemoved { .. } => before
            .items
            .iter()
            .filter(|(text, _)| !present.contains_key(text.as_str()))
            .map(|(_, item)| (*item).clone())
            .collect(),
        Rule::FieldChanged {
            field: name,
            from,
            to,
            ..
        } => now
            .items
            .iter()
            .filter_map(|(text, item)| {
                let old = field(known.get(text.as_str())?, name);
                let new = field(item, name);
                let moved = !same_scalar(old, new)
                    && from.as_ref().is_none_or(|wanted| same_scalar(old, wanted))
                    && to.as_ref().is_none_or(|wanted| same_scalar(new, wanted));
                moved.then(|| (*item).clone())
            })
            .collect(),
    };
    let mut errors = now.errors;
    if found.len() > MAX_OCCURRENCES {
        errors.push(format!(
            "{} occurrences dropped; at most {MAX_OCCURRENCES} are raised for one change",
            found.len() - MAX_OCCURRENCES
        ));
        found.truncate(MAX_OCCURRENCES);
    }
    Diff {
        occurrences: found,
        errors,
    }
}
