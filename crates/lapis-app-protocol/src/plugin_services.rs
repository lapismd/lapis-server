//! Bounded native service messages. Inputs intentionally do not implement Debug.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;
use uuid::Uuid;

#[derive(Clone, Deserialize, Serialize, JsonSchema, TS)]
#[serde(deny_unknown_fields)]
pub struct PluginServiceCall {
    pub service: String,
    pub version: u16,
    pub operation: String,
    #[ts(type = "unknown")]
    pub input: Value,
}

#[derive(Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PluginServiceCommand {
    Open {
        plugin: String,
    },
    Call {
        lease: Uuid,
        request: PluginServiceCall,
    },
    Close {
        lease: Uuid,
    },
}

#[derive(Deserialize, Serialize, JsonSchema, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PluginServiceReply {
    Opened {
        lease: Uuid,
    },
    Value {
        #[ts(type = "unknown")]
        value: Value,
    },
    Done,
}

pub fn valid_service_name(name: &str) -> bool {
    valid_name(name, 64, false)
}

pub fn valid_operation_name(name: &str) -> bool {
    valid_name(name, 96, true)
}

fn valid_name(name: &str, max: usize, dots: bool) -> bool {
    let mut bytes = name.bytes();
    name.len() <= max
        && bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || (dots && b == b'.')
        })
}

pub fn valid_service_value(value: &Value) -> bool {
    fn visit(value: &Value, depth: usize, remaining: &mut usize) -> bool {
        if depth > 32 || *remaining == 0 {
            return false;
        }
        *remaining -= 1;
        match value {
            Value::Array(items) => items.iter().all(|v| visit(v, depth + 1, remaining)),
            Value::Object(items) => items.values().all(|v| visit(v, depth + 1, remaining)),
            _ => true,
        }
    }
    visit(value, 0, &mut 16384)
        && serde_json::to_vec(value).is_ok_and(|bytes| bytes.len() <= 1024 * 1024)
}
