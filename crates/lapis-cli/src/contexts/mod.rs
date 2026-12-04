mod commands;
#[cfg(unix)]
mod store;

pub(crate) use commands::{ContextCommand, run};

use crate::{args::Cli, client, errors::failure};
use lapis_app_protocol::content::{ContentError, ContentErrorCode};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Context {
    target: String,
    vault: Option<Uuid>,
    token_file: Option<PathBuf>,
}

impl Context {
    fn validate(&mut self) -> Result<(), ContentError> {
        if self.target == "desktop" {
            if self.token_file.is_some() {
                return Err(invalid(
                    "Desktop contexts use approved Desktop access. Omit --token-file.",
                ));
            }
        } else {
            let origin = client::target(Some(&self.target)).map_err(|_| {
                invalid("Use desktop, an HTTPS origin, or an HTTP loopback origin as the target.")
            })?;
            self.target = origin.origin().ascii_serialization();
        }
        if self.vault.is_some_and(|vault| vault.is_nil()) {
            return Err(invalid("Use a nonnil vault UUID."));
        }
        if self
            .token_file
            .as_ref()
            .is_some_and(|path| !path.is_absolute() || path.to_str().is_none())
        {
            return Err(invalid(
                "Use an absolute UTF-8 path to the protected token file.",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u32,
    active: Option<String>,
    contexts: BTreeMap<String, Context>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            active: None,
            contexts: BTreeMap::new(),
        }
    }
}

fn valid_name(name: &str) -> bool {
    name.len() <= 64
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn invalid(message: &str) -> ContentError {
    ContentError {
        message: message.into(),
        ..failure(ContentErrorCode::InvalidRequest)
    }
}

fn unknown() -> ContentError {
    invalid("Unknown CLI context. Run lapis context list to see saved names.")
}

#[cfg(not(unix))]
mod store {
    use super::*;

    pub(super) fn read() -> Result<Config, ContentError> {
        Err(failure(ContentErrorCode::Unsupported))
    }

    pub(super) fn update(
        _: impl FnOnce(&mut Config) -> Result<(), ContentError>,
    ) -> Result<(), ContentError> {
        Err(failure(ContentErrorCode::Unsupported))
    }
}

pub(crate) fn resolve(args: &mut Cli) -> Result<Option<Uuid>, ContentError> {
    if args.context.is_some() && args.target.is_some() {
        return Err(invalid("Use either --context or --target."));
    }
    if args.target.is_some() {
        return Ok(None);
    }
    if !cfg!(unix) && args.context.is_none() {
        return Ok(None);
    }
    let mut config = match store::read() {
        Ok(config) => config,
        Err(_)
            if args.context.is_none()
                && args.command.is_help()
                && crate::operations::selected_vault(&args.command, None)?.is_none() =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    let Some(name) = args.context.as_ref().or(config.active.as_ref()) else {
        return Ok(None);
    };
    let selected = config.contexts.remove(name).ok_or_else(unknown)?;
    if selected.target != "desktop" && args.token_file.is_none() && !args.token_stdin {
        args.token_file = Some(selected.token_file.ok_or_else(|| {
            invalid("Supply --token-file or --token-stdin, or save a token file for this context.")
        })?);
    }
    args.target = Some(selected.target);
    Ok(selected.vault)
}
