use crate::{contexts::ContextCommand, validation};
use clap::{Args, Parser, Subcommand};
use lapis_app_protocol::content::*;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Parser)]
#[command(
    name = "lapis",
    version,
    disable_help_subcommand = true,
    after_help = crate::operations::overview(),
    about = "Read notes and invoke permitted plugin operations through a Lapis content host"
)]
pub(crate) struct Cli {
    /// Explicit Desktop or URL target. Bypasses any active context.
    #[arg(long, global = true)]
    pub target: Option<String>,
    /// Use a named context for this invocation.
    #[arg(long, global = true)]
    pub context: Option<String>,
    /// Read the scoped bearer credential from a protected file (Unix).
    #[arg(long, global = true, conflicts_with = "token_stdin")]
    pub token_file: Option<PathBuf>,
    /// Read the scoped bearer credential from stdin until EOF.
    #[arg(long, global = true)]
    pub token_stdin: bool,
    /// Emit one stable reply JSON value to stdout.
    #[arg(long, global = true)]
    pub json: bool,
    /// Maximum time for the complete HTTP request and response.
    #[arg(long, global = true, default_value_t = 15000, value_parser = clap::value_parser!(u64).range(1..=120000))]
    pub timeout_ms: u64,
    #[command(subcommand)]
    pub command: Command,
}
#[derive(Subcommand)]
pub(crate) enum Command {
    /// Manage saved hosts, vaults and their credentials.
    Context {
        #[command(subcommand)]
        command: ContextCommand,
    },
    /// Install or remove the command for the current user.
    Cli {
        #[command(subcommand)]
        command: Installation,
    },
    /// Read contributed command help or search its Markdown guides.
    Help {
        /// Admitted vault UUID for live command help.
        #[arg(long)]
        vault: Option<Uuid>,
        #[arg(short = 'k')]
        keyword: Option<String>,
        words: Vec<String>,
    },
    #[command(external_subcommand)]
    Operation(Vec<String>),
    /// Show operations advertised by the selected host and credential.
    Capabilities,
    /// Discover admitted vault identities.
    Vault {
        #[command(subcommand)]
        command: Vault,
    },
    /// List or read saved notes in an admitted vault.
    Note {
        #[command(subcommand)]
        command: Note,
    },
    /// Bridge an MCP subprocess client to the selected content host.
    Mcp {
        #[command(subcommand)]
        command: Mcp,
    },
}
#[derive(Subcommand)]
pub(crate) enum Mcp {
    Serve {
        /// Reserve stdin/stdout for MCP; reuse Desktop access or supply --token-file.
        #[arg(long, required = true)]
        stdio: bool,
    },
}
#[derive(Subcommand)]
pub(crate) enum Vault {
    List(Page),
}
#[derive(Subcommand)]
pub(crate) enum Note {
    List {
        /// Admitted vault UUID. Defaults to the selected context's vault.
        #[arg(long)]
        vault: Option<Uuid>,
        #[arg(long)]
        directory: Option<String>,
        #[command(flatten)]
        page: Page,
    },
    Read {
        /// Admitted vault UUID. Defaults to the selected context's vault.
        #[arg(long)]
        vault: Option<Uuid>,
        #[arg(long)]
        path: String,
    },
}
#[derive(Args)]
pub(crate) struct Page {
    #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u16).range(1..=100))]
    limit: u16,
    #[arg(long)]
    cursor: Option<String>,
}
impl Page {
    fn query(&self) -> ContentPageQuery {
        ContentPageQuery {
            limit: self.limit,
            cursor: self.cursor.clone(),
        }
    }
}
impl Command {
    pub(crate) fn is_help(&self) -> bool {
        matches!(self, Self::Help { .. })
            || matches!(self, Self::Operation(words) if words.iter().take_while(|w| *w != "--").any(|w| w == "--help" || w == "-h"))
    }

    pub(crate) fn content(
        &self,
        default_vault: Option<Uuid>,
    ) -> Result<Option<ContentCommand>, ContentError> {
        Ok(Some(match self {
            Self::Cli { .. }
            | Self::Context { .. }
            | Self::Mcp { .. }
            | Self::Help { .. }
            | Self::Operation(_) => {
                return Ok(None);
            }
            Self::Capabilities => ContentCommand::Capabilities {},
            Self::Vault {
                command: Vault::List(page),
            } => ContentCommand::ListVaults { page: page.query() },
            Self::Note {
                command:
                    Note::List {
                        vault,
                        directory,
                        page,
                    },
            } => ContentCommand::ListNotes {
                vault_id: validation::vault(vault.or(default_vault))?,
                directory: directory.clone(),
                page: page.query(),
            },
            Self::Note {
                command: Note::Read { vault, path },
            } => ContentCommand::ReadNote {
                vault_id: validation::vault(vault.or(default_vault))?,
                path: path.clone(),
            },
        }))
    }
}

#[derive(Subcommand)]
pub(crate) enum Installation {
    Status,
    Install {
        /// Explicitly replace another Lapis-owned installation source.
        #[arg(long)]
        replace: bool,
        /// Explicitly add a marked PATH entry to Bash or Zsh configuration.
        #[arg(long, value_parser = ["bash", "zsh"])]
        setup_path: Option<String>,
    },
    Uninstall {
        /// Remove unchanged PATH entries previously created by Lapis.
        #[arg(long)]
        remove_path: bool,
    },
}
