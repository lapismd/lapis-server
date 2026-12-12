//! The `plugin-action` executor: runs one native operation as the vault's
//! internal engine principal (SRV-WFL-036 to SRV-WFL-038).
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use lapis_app_protocol::content::{
    ContentEffect, ContentEffectStatus, ContentError, ContentErrorCode,
};
use lapis_app_protocol::operations::{OPERATION_PROTOCOL_MAJOR, OperationRequest};
use lapis_workflow_core::executor::{ActionContext, Executor, Outcome, Redactor};
use lapis_workflow_core::plugin::coerce_inputs;
use lapis_workflow_core::run::Stream;
use serde_json::Value;
use uuid::Uuid;

use super::catalog::descriptor;
use super::hub::ActionHub;
use crate::services::plugin_operations::failure;

/// The most result text a step writes to evidence.
const MAX_RESULT_BYTES: usize = 8 * 1024;

pub(in crate::services::workflows) struct PluginActionExecutor {
    hub: Arc<ActionHub>,
}

impl PluginActionExecutor {
    pub(in crate::services::workflows) fn new(hub: Arc<ActionHub>) -> Self {
        Self { hub }
    }
}

fn failed(ctx: &ActionContext<'_>, message: impl AsRef<str>) -> Outcome {
    Outcome::Failed {
        message: Redactor::redact(ctx.secrets, message.as_ref()),
        exit_code: None,
    }
}

fn truncated(text: String) -> String {
    if text.len() <= MAX_RESULT_BYTES {
        return text;
    }
    let mut cut = MAX_RESULT_BYTES;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}… (truncated)", &text[..cut])
}

fn describe(error: &ContentError) -> String {
    format!(
        "{:?}: {} (effect {:?})",
        error.code, error.message, error.effect
    )
}

#[async_trait]
impl Executor for PluginActionExecutor {
    async fn execute(&self, ctx: &ActionContext<'_>) -> Outcome {
        let Some((id, input)) = ctx.action.plugin_action_call() else {
            return failed(ctx, "the step names no plugin action");
        };
        let registry = self.hub.registry();
        let Some(resolved) = registry.get(&id) else {
            let reason = registry.problem(&id).unwrap_or_default();
            return failed(ctx, format!("{reason}; the step was not started"));
        };
        let input = match coerce_inputs(resolved, &input) {
            Ok(input) => input,
            Err(reason) => return failed(ctx, format!("plugin action `{id}`: {reason}")),
        };
        let run = ctx
            .env
            .get("LAPIS_WORKFLOW_RUN_ID")
            .map(String::as_str)
            .unwrap_or_default();
        let Some(grant) = self.hub.grant_of(run) else {
            return failed(
                ctx,
                format!("plugin action `{id}` has no grant for this run"),
            );
        };
        let Some(operations) = self.hub.operations() else {
            return failed(ctx, "this host has no native operations");
        };
        let Some(current) = descriptor(&operations, &resolved.operation_key) else {
            return failed(
                ctx,
                format!(
                    "operation `{}` is no longer offered",
                    resolved.operation_key
                ),
            );
        };
        let write = current.effect == ContentEffect::Write;
        let effect = if write { "write" } else { "read" };
        let version = current.version;
        if version != resolved.version {
            return failed(
                ctx,
                format!(
                    "operation `{}` changed from version {} to {version}; register the action again",
                    resolved.operation_key, resolved.version
                ),
            );
        }
        let client = match self.hub.client() {
            Ok(client) => client,
            Err(reason) => return failed(ctx, reason),
        };
        let keys: Vec<&str> = input.keys().map(String::as_str).collect();
        ctx.sink.note(format!(
            "plugin action `{id}` started: plugin `{}`, operation `{}` version {version} ({effect}), inputs [{}], grant {}",
            resolved.declaration.plugin_id,
            resolved.operation_key,
            keys.join(", "),
            grant.digest
        ));
        let request = OperationRequest {
            protocol_version: OPERATION_PROTOCOL_MAJOR,
            request_id: Uuid::new_v4(),
            version,
            input: Value::Object(input),
        };
        let (key, cancel) = (resolved.operation_key.clone(), ctx.cancel.clone());
        let started = Instant::now();
        let call = tokio::task::spawn_blocking(move || {
            operations.invoke(&client, &grant.snapshot, &key, &request, &|| {
                if cancel.is_cancelled() {
                    Err(failure(
                        ContentErrorCode::Unavailable,
                        "The run was cancelled",
                    ))
                } else {
                    Ok(())
                }
            })
        });
        let finish = |status: &str| {
            ctx.sink.note(format!(
                "plugin action `{id}` {status} after {} ms",
                started.elapsed().as_millis()
            ));
        };
        let result = tokio::select! {
            joined = call => joined,
            () = ctx.cancel.cancelled() => {
                finish("cancelled");
                if write {
                    ctx.sink.note(format!("plugin action `{id}`: the write's effect may be unknown"));
                }
                return Outcome::Cancelled;
            }
            () = tokio::time::sleep(ctx.action.timeout()) => {
                finish("timed out");
                if write {
                    ctx.sink.note(format!("plugin action `{id}`: the write's effect may be unknown"));
                }
                return Outcome::TimedOut;
            }
        };
        match result {
            Ok(Ok(value)) => {
                finish("succeeded");
                let text = truncated(value.to_string());
                ctx.sink.log(
                    Stream::Stdout,
                    format!("{}\n", Redactor::redact(ctx.secrets, &text)),
                );
                ctx.sink.output(value);
                Outcome::Succeeded
            }
            Ok(Err(error)) => {
                finish("failed");
                let message = Redactor::redact(
                    ctx.secrets,
                    &format!("plugin action `{id}` failed: {}", describe(&error)),
                );
                if write && error.effect != ContentEffectStatus::NotStarted {
                    ctx.sink.note(format!(
                        "plugin action `{id}` is not retried: the write reported effect {:?}",
                        error.effect
                    ));
                    Outcome::Fatal { message }
                } else {
                    Outcome::Failed {
                        message,
                        exit_code: None,
                    }
                }
            }
            Err(_) => {
                finish("failed");
                if write {
                    ctx.sink.note(format!(
                        "plugin action `{id}` is not retried: the write's effect is unknown"
                    ));
                    Outcome::Fatal {
                        message: format!(
                            "plugin action `{id}` failed: the operation did not finish"
                        ),
                    }
                } else {
                    failed(
                        ctx,
                        format!("plugin action `{id}` failed: the operation did not finish"),
                    )
                }
            }
        }
    }
}
