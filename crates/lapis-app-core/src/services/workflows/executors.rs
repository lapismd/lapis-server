//! The executor registry every vault's engine runs (SRV-WFL-003).
use std::sync::Arc;

use super::plugin_actions::{ActionHub, PluginActionExecutor};
use lapis_workflow_core::executor::{
    ExecutorRegistry, NoteWriter, SetMetadataExecutor, WebhookConfig, WebhookExecutor,
};

/// `command`, `delay`, `webhook`, `set-metadata` and `plugin-action`; the
/// others need the operator's webhook policy, the vault's note writer and the
/// vault's plugin action hub.
pub(super) fn registry(
    webhook: &WebhookConfig,
    writer: Arc<dyn NoteWriter>,
    actions: Arc<ActionHub>,
) -> ExecutorRegistry {
    let mut registry = ExecutorRegistry::with_defaults();
    registry.register("webhook", Arc::new(WebhookExecutor::new(webhook.clone())));
    registry.register("set-metadata", Arc::new(SetMetadataExecutor::new(writer)));
    registry.register(
        "plugin-action",
        Arc::new(PluginActionExecutor::new(actions)),
    );
    registry
}
