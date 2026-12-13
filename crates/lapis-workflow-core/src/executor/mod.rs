//! Executor contract and registry (SRV-WFL-003).

mod cancel;
mod command;
mod confine;
mod delay;
mod note_writer;
mod redact;
mod set_metadata;
mod webhook;

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;

pub use cancel::CancelToken;
pub use command::CommandExecutor;
pub use confine::{confine_file, resolve_cwd};
pub use delay::DelayExecutor;
pub use note_writer::{Frontmatter, NoteWriter, WriteError};
pub use redact::Redactor;
pub use set_metadata::{MAX_CONFLICT_RETRIES, SetMetadataExecutor};
pub use webhook::{WebhookConfig, WebhookExecutor};

use crate::definition::Action;
use crate::run::Stream;

/// Receives output as it is produced.
pub trait EvidenceSink: Send + Sync {
    fn log(&self, stream: Stream, text: String);

    /// Records a run-level note about the step; sinks without notes log it.
    fn note(&self, text: String) {
        self.log(Stream::Stderr, format!("{text}\n"));
    }

    /// Offers the value the step produced to later steps as
    /// `steps.<id>.output`. It is held in memory for the run only.
    fn output(&self, _value: serde_json::Value) {}
}

/// Everything an executor may use; it has no other authority.
pub struct ActionContext<'a> {
    pub action: &'a Action,
    pub vault_root: &'a Path,
    /// Values that must never appear in evidence.
    pub secrets: &'a [String],
    /// Extra environment such as the run id; the action's own `env` wins.
    pub env: &'a BTreeMap<String, String>,
    pub cancel: &'a CancelToken,
    pub sink: &'a dyn EvidenceSink,
}

/// Terminal result of one attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    Failed {
        message: String,
        exit_code: Option<i32>,
    },
    TimedOut,
    Cancelled,
    /// Failed in a way that retrying could repeat an effect (SRV-WFL-038).
    Fatal {
        message: String,
    },
}

#[async_trait]
pub trait Executor: Send + Sync {
    async fn execute(&self, ctx: &ActionContext<'_>) -> Outcome;
}

/// Executors by kind. Registering a kind never alters another.
#[derive(Default, Clone)]
pub struct ExecutorRegistry {
    kinds: HashMap<String, Arc<dyn Executor>>,
}

impl ExecutorRegistry {
    /// A registry with the v1 `command` executor.
    pub fn with_command() -> Self {
        let mut registry = Self::default();
        registry.register("command", Arc::new(CommandExecutor::default()));
        registry
    }

    /// A registry with every executor that needs no host configuration:
    /// `command` and `delay`. `webhook` and `set-metadata` need operator
    /// policy or a note writer and are registered by the host.
    pub fn with_defaults() -> Self {
        let mut registry = Self::with_command();
        registry.register("delay", Arc::new(DelayExecutor));
        registry
    }

    pub fn register(&mut self, kind: &str, executor: Arc<dyn Executor>) {
        self.kinds.insert(kind.to_string(), executor);
    }

    pub fn get(&self, kind: &str) -> Option<&Arc<dyn Executor>> {
        self.kinds.get(kind)
    }
}
