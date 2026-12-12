//! The native operation registry seen as the engine's catalog (SRV-WFL-032).
use lapis_app_protocol::content::ContentEffect;
use lapis_app_protocol::operations::OperationDescriptor;
use lapis_workflow_core::plugin::{OperationCatalog, OperationShape};
use serde_json::Value;

use crate::services::plugin_operations::{OperationRegistry, operation_key};

pub(super) fn descriptor<'a>(
    registry: &'a OperationRegistry,
    key: &str,
) -> Option<&'a OperationDescriptor> {
    registry
        .installed_descriptors()
        .find(|descriptor| operation_key(&descriptor.plugin_id, &descriptor.id) == key)
}

fn types(schema: &Value) -> Vec<String> {
    match schema.get("type") {
        Some(Value::String(name)) => vec![name.clone()],
        Some(Value::Array(names)) => names
            .iter()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) struct Native<'a>(pub &'a OperationRegistry);

impl OperationCatalog for Native<'_> {
    fn shape(&self, key: &str) -> Option<OperationShape> {
        let descriptor = descriptor(self.0, key)?;
        let schema = &descriptor.input_schema;
        Some(OperationShape {
            version: descriptor.version,
            write: descriptor.effect == ContentEffect::Write,
            properties: schema["properties"]
                .as_object()
                .map(|map| map.iter().map(|(k, v)| (k.clone(), types(v))).collect())
                .unwrap_or_default(),
            required: schema["required"]
                .as_array()
                .map(|names| {
                    names
                        .iter()
                        .filter_map(|name| name.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}
