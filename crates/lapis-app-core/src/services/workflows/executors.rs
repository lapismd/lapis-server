//! The executor registry every vault's engine runs (SRV-WFL-003).
use std::sync::Arc;

use lapis_workflow_core::executor::{
    ExecutorRegistry, NoteWriter, SetMetadataExecutor, WebhookConfig, WebhookExecutor,
};

/// `command`, `delay`, `webhook` and `set-metadata`; the last two need the
/// operator's webhook policy and the vault's note writer.
pub(super) fn registry(webhook: &WebhookConfig, writer: Arc<dyn NoteWriter>) -> ExecutorRegistry {
    let mut registry = ExecutorRegistry::with_defaults();
    registry.register("webhook", Arc::new(WebhookExecutor::new(webhook.clone())));
    registry.register("set-metadata", Arc::new(SetMetadataExecutor::new(writer)));
    registry
}
