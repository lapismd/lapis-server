use super::{Config, Context, invalid, store, unknown, valid_name};
use crate::{args::Cli, errors};
use clap::Subcommand;
use lapis_app_protocol::content::ContentError;
use serde::Serialize;
use std::{
    io::{self, Write},
    process::ExitCode,
};
use uuid::Uuid;

#[derive(Subcommand)]
pub(crate) enum ContextCommand {
    /// Save or replace a context definition.
    Set {
        name: String,
        /// Default admitted vault UUID for CLI operations.
        #[arg(long)]
        vault: Option<Uuid>,
    },
    /// Make a saved context active for subsequent invocations.
    Use { name: String },
    /// List saved contexts and mark the active one.
    List,
    /// Show a named context or the active context.
    Show { name: Option<String> },
    /// Clear the active context and restore the Desktop default.
    Clear,
    /// Remove an inactive context.
    Remove { name: String },
}

#[derive(Serialize)]
struct Summary<'a> {
    name: &'a str,
    target: &'a str,
    vault: Option<Uuid>,
    active: bool,
    has_token_file: bool,
}

impl<'a> Summary<'a> {
    fn new(config: &Config, name: &'a str, context: &'a Context) -> Self {
        Self {
            name,
            target: &context.target,
            vault: context.vault,
            active: config.active.as_deref() == Some(name),
            has_token_file: context.token_file.is_some(),
        }
    }

    fn write(&self, out: &mut impl Write) -> io::Result<()> {
        let vault = self.vault.map_or_else(|| "-".into(), |id| id.to_string());
        let marker = if self.active { "*" } else { " " };
        let credential = if self.has_token_file {
            "token file"
        } else {
            "-"
        };
        writeln!(
            out,
            "{marker} {}\t{}\t{vault}\t{credential}",
            self.name, self.target
        )
    }
}

pub(crate) fn run(command: &ContextCommand, args: &Cli) -> ExitCode {
    match execute(command, args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "{}", error.message);
            ExitCode::from(errors::exit_code(error.code))
        }
    }
}

fn execute(command: &ContextCommand, args: &Cli) -> Result<(), ContentError> {
    use ContextCommand::*;
    if args.context.is_some() || args.token_stdin {
        return Err(invalid(
            "Context management does not take --context or --token-stdin.",
        ));
    }
    if !matches!(command, Set { .. }) && (args.target.is_some() || args.token_file.is_some()) {
        return Err(invalid("Use --target and --token-file with context set."));
    }
    if matches!(command, List | Show { .. }) {
        return inspect(command, &store::read()?, args.json);
    }
    if args.json {
        return Err(invalid("Use --json with context list or context show."));
    }
    match command {
        Set { name, vault } => {
            if !valid_name(name) {
                return Err(invalid(
                    "Use a context name of 1–64 ASCII letters, digits, hyphens or underscores, starting with a letter or digit.",
                ));
            }
            let target = args.target.clone().ok_or_else(|| {
                invalid("Supply --target desktop or a URL when saving a context.")
            })?;
            let token_file = args
                .token_file
                .as_ref()
                .map(std::path::absolute)
                .transpose()
                .map_err(|_| invalid("Cannot resolve the token file path."))?;
            let mut selected = Context {
                target,
                vault: *vault,
                token_file,
            };
            selected.validate()?;
            store::update(|config| {
                config.contexts.insert(name.clone(), selected);
                Ok(())
            })
        }
        Use { name } => store::update(|config| {
            if !config.contexts.contains_key(name) {
                return Err(unknown());
            }
            config.active = Some(name.clone());
            Ok(())
        }),
        Clear => store::update(|config| {
            config.active = None;
            Ok(())
        }),
        Remove { name } => store::update(|config| {
            if config.active.as_ref() == Some(name) {
                return Err(invalid(
                    "This context is active. Clear it or switch contexts before removing it.",
                ));
            }
            config.contexts.remove(name).ok_or_else(unknown)?;
            Ok(())
        }),
        List | Show { .. } => unreachable!(),
    }
}

fn inspect(command: &ContextCommand, config: &Config, json: bool) -> Result<(), ContentError> {
    let mut out = io::stdout().lock();
    let result = match command {
        ContextCommand::List => {
            let entries: Vec<_> = config
                .contexts
                .iter()
                .map(|(name, context)| Summary::new(config, name, context))
                .collect();
            if json {
                write_json(&mut out, &entries)
            } else {
                entries.iter().try_for_each(|entry| entry.write(&mut out))
            }
        }
        ContextCommand::Show { name } => {
            let entry = name
                .as_ref()
                .or(config.active.as_ref())
                .map(|name| {
                    let context = config.contexts.get(name).ok_or_else(unknown)?;
                    Ok(Summary::new(config, name, context))
                })
                .transpose()?;
            if json {
                write_json(&mut out, &entry)
            } else if let Some(entry) = entry {
                entry.write(&mut out)
            } else {
                writeln!(out, "No active context. The default target is Desktop.")
            }
        }
        _ => unreachable!(),
    };
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(_) => Err(ContentError {
            message: "Cannot write CLI context output.".into(),
            ..errors::failure(lapis_app_protocol::content::ContentErrorCode::Unavailable)
        }),
    }
}

fn write_json(out: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value).map_err(|error| {
        io::Error::new(error.io_error_kind().unwrap_or(io::ErrorKind::Other), error)
    })?;
    writeln!(out)
}
