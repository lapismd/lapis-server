//! A test provider standing in for a plugin's native operations.
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lapis_app_protocol::content::{
    ContentEffect, ContentEffectStatus, ContentError, ContentErrorCode,
};
use lapis_app_protocol::operations::*;
use serde_json::{Value, json};

use crate::services::Client;
use crate::services::plugin_operations::{OperationProvider, OperationRegistry};

type Result<T> = std::result::Result<T, ContentError>;

/// How the next `demo.write` calls behave.
#[derive(Clone, Default)]
pub(super) enum Mode {
    #[default]
    Ok,
    /// Fails before any effect.
    NotStarted,
    /// Fails after an unknown effect.
    Unknown,
    /// Blocks for this long, then succeeds.
    Sleep(Duration),
}

#[derive(Default)]
pub(super) struct Fake {
    pub mode: Mutex<Mode>,
    pub calls: Mutex<Vec<(String, Value)>>,
    pub version: u32,
}

impl Fake {
    pub(super) fn new(version: u32) -> Arc<Self> {
        Arc::new(Self {
            version,
            ..Self::default()
        })
    }

    pub(super) fn set(&self, mode: Mode) {
        *self.mode.lock().unwrap() = mode;
    }

    pub(super) fn calls(&self) -> Vec<(String, Value)> {
        self.calls.lock().unwrap().clone()
    }
}

fn descriptor(id: &str, version: u32, effect: ContentEffect, schema: Value) -> OperationDescriptor {
    let arguments = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(|field| OperationArgument {
            flag: field.to_lowercase(),
            field: field.clone(),
            description: "input".into(),
            required: schema["required"]
                .as_array()
                .is_some_and(|names| names.iter().any(|n| n == field)),
            json: false,
        })
        .collect();
    OperationDescriptor {
        plugin_id: "demo".into(),
        id: id.into(),
        version,
        description: format!("Demo {id}"),
        permission: if effect == ContentEffect::Write {
            "demo:write".into()
        } else {
            "demo:read".into()
        },
        effect,
        input_schema: schema,
        output_schema: json!({"type": "object"}),
        help: OperationHelp {
            command: vec!["demo".into(), id.into()],
            summary: format!("Demo {id}"),
            markdown: "Demo".into(),
            examples: vec![],
            keywords: vec![],
            arguments,
        },
    }
}

impl OperationProvider for Fake {
    fn descriptors(&self) -> Vec<OperationDescriptor> {
        vec![
            descriptor(
                "echo",
                self.version,
                ContentEffect::ReadOnly,
                json!({"type": "object", "additionalProperties": false,
                    "properties": {"text": {"type": "string"}, "count": {"type": "integer"},
                                   "flag": {"type": "boolean"}},
                    "required": ["text"]}),
            ),
            descriptor(
                "write",
                self.version,
                ContentEffect::Write,
                json!({"type": "object", "additionalProperties": false,
                    "properties": {"text": {"type": "string"}, "version": {"type": "string"}},
                    "required": ["text"]}),
            ),
        ]
    }

    fn available(&self, _client: &Client) -> Result<bool> {
        Ok(true)
    }

    fn invoke(&self, _client: &Client, id: &str, request: &OperationRequest) -> Result<Value> {
        self.calls
            .lock()
            .unwrap()
            .push((id.to_string(), request.input.clone()));
        if id == "echo" {
            return Ok(json!({"echo": request.input["text"], "count": request.input["count"]}));
        }
        let mode = self.mode.lock().unwrap().clone();
        let error = |code, effect, message: &str| ContentError {
            code,
            message: message.into(),
            effect,
        };
        match mode {
            Mode::Ok => Ok(json!({"written": request.input["text"], "version": "v2"})),
            Mode::NotStarted => Err(error(
                ContentErrorCode::Busy,
                ContentEffectStatus::NotStarted,
                "busy",
            )),
            Mode::Unknown => Err(error(
                ContentErrorCode::OutcomeUnknown,
                ContentEffectStatus::Unknown,
                "outcome unknown",
            )),
            Mode::Sleep(time) => {
                std::thread::sleep(time);
                Ok(json!({"written": request.input["text"]}))
            }
        }
    }
}

pub(super) fn registry(fake: &Arc<Fake>) -> Arc<OperationRegistry> {
    let mut registry = OperationRegistry::default();
    registry.register(fake.clone()).expect("valid descriptors");
    Arc::new(registry)
}
