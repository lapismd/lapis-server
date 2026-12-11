use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use super::note_writer::{Frontmatter, NoteWriter, WriteError};
use super::{ActionContext, Executor, Outcome, Redactor, confine_file};
use crate::run::{OwnWrite, Stream};

/// Extra attempts after a version conflict before the action fails.
pub const MAX_CONFLICT_RETRIES: u32 = 3;

/// Adds, updates and removes frontmatter properties (SRV-WFL-018).
///
/// `with.path` defaults to the trigger event's `path` (`LAPIS_EVENT_PATH`).
pub struct SetMetadataExecutor {
    writer: Arc<dyn NoteWriter>,
}

impl SetMetadataExecutor {
    pub fn new(writer: Arc<dyn NoteWriter>) -> Self {
        Self { writer }
    }
}

struct Edit {
    set: Frontmatter,
    remove: Vec<String>,
    only_if_missing: bool,
}

fn failed(ctx: &ActionContext<'_>, message: impl AsRef<str>) -> Outcome {
    Outcome::Failed {
        message: Redactor::redact(ctx.secrets, message.as_ref()),
        exit_code: None,
    }
}

fn edit_of(ctx: &ActionContext<'_>) -> Result<Edit, String> {
    let with = &ctx.action.with;
    let set = match with.get("set") {
        Some(Value::Object(map)) => map.clone(),
        None => Frontmatter::new(),
        Some(_) => return Err("`with.set` must be a map".into()),
    };
    if set.keys().any(|key| key.trim().is_empty()) {
        return Err("property names must not be empty".into());
    }
    let remove = match with.get("remove") {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string))
            .collect::<Option<Vec<_>>>()
            .ok_or("`with.remove` must list property names")?,
        None => Vec::new(),
        Some(_) => return Err("`with.remove` must be a list".into()),
    };
    let only_if_missing = with
        .get("only_if_missing")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(Edit {
        set,
        remove,
        only_if_missing,
    })
}

/// Applies the edit; the result is `None` when nothing would change.
fn apply(edit: &Edit, current: &Frontmatter) -> (Option<Frontmatter>, Vec<String>) {
    let mut next = current.clone();
    let mut changes = Vec::new();
    for (key, value) in &edit.set {
        let present = current.get(key).is_some_and(|v| !v.is_null());
        if edit.only_if_missing && present {
            continue;
        }
        if current.get(key) != Some(value) {
            next.insert(key.clone(), value.clone());
            changes.push(format!("set {key}"));
        }
    }
    for key in &edit.remove {
        if next.remove(key).is_some() {
            changes.push(format!("removed {key}"));
        }
    }
    ((!changes.is_empty()).then_some(next), changes)
}

impl SetMetadataExecutor {
    async fn update(&self, ctx: &ActionContext<'_>, path: &str, edit: &Edit) -> Outcome {
        let Some(own) = OwnWrite::from_env(ctx.env) else {
            return failed(ctx, "the run identity is unavailable");
        };
        for attempt in 0..=MAX_CONFLICT_RETRIES {
            if ctx.cancel.is_cancelled() {
                return Outcome::Cancelled;
            }
            let (version, current) = match self.writer.read_frontmatter(path).await {
                Ok(read) => read,
                Err(error) => {
                    return failed(ctx, format!("could not read `{path}`: {}", reason(&error)));
                }
            };
            let (next, changes) = apply(edit, &current);
            let Some(next) = next else {
                ctx.sink.log(Stream::Stdout, format!("{path}: no change\n"));
                return Outcome::Succeeded;
            };
            match self
                .writer
                .write_frontmatter_if_version(path, &version, &next, &own)
                .await
            {
                Ok(()) => {
                    let line = format!("{path}: {}\n", changes.join(", "));
                    ctx.sink
                        .log(Stream::Stdout, Redactor::redact(ctx.secrets, &line));
                    return Outcome::Succeeded;
                }
                Err(WriteError::Conflict) if attempt < MAX_CONFLICT_RETRIES => {
                    ctx.sink
                        .log(Stream::Stderr, format!("{path}: changed; retrying\n"));
                }
                Err(error) => {
                    let detail = reason(&error);
                    return failed(ctx, format!("could not write `{path}`: {detail}"));
                }
            }
        }
        failed(ctx, format!("could not write `{path}`: conflict"))
    }
}

fn reason(error: &WriteError) -> String {
    match error {
        WriteError::Conflict => "the note changed concurrently (conflict)".into(),
        WriteError::Other(message) => message.clone(),
    }
}

#[async_trait]
impl Executor for SetMetadataExecutor {
    async fn execute(&self, ctx: &ActionContext<'_>) -> Outcome {
        let edit = match edit_of(ctx) {
            Ok(edit) => edit,
            Err(message) => return failed(ctx, message),
        };
        let path = ctx
            .action
            .with
            .get("path")
            .and_then(Value::as_str)
            .or_else(|| ctx.env.get("LAPIS_EVENT_PATH").map(String::as_str))
            .unwrap_or("");
        match confine_file(ctx.vault_root, path) {
            Ok(path) => self.update(ctx, &path, &edit).await,
            Err(message) => failed(ctx, message),
        }
    }
}
