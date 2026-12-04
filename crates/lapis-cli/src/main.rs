mod args;
mod client;
mod contexts;
mod credential;
mod desktop;
mod errors;
mod installation;
mod mcp;
mod operations;
mod output;
mod validation;

use clap::Parser;
use lapis_app_protocol::content::*;
use std::{
    io::{self, Write},
    process::ExitCode,
};
use uuid::Uuid;

fn main() -> ExitCode {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "Cannot start CLI runtime");
        return ExitCode::from(7);
    };
    let result = runtime.block_on(run());
    // MCP drains its async services before returning. Tokio's stdin reader uses
    // blocking IO that cannot be cancelled when a client closes only stdout;
    // do not let that reader prevent this standalone process from exiting.
    runtime.shutdown_background();
    result
}

async fn run() -> ExitCode {
    let mut args = args::Cli::parse();
    match &args.command {
        args::Command::Cli { command } => return installation::run(command, args.json),
        args::Command::Context { command } => return contexts::run(command, &args),
        _ => {}
    }
    let default_vault = match contexts::resolve(&mut args) {
        Ok(vault) => vault,
        Err(error) => return report_local_error(&args, error),
    };
    let content = match args.command.content(default_vault) {
        Ok(content) => content,
        Err(error) => return report_local_error(&args, error),
    };
    let offline_help = if args.command.is_help() {
        match operations::selected_vault(&args.command, default_vault) {
            Ok(vault) => vault.is_none(),
            Err(error) => return report_local_error(&args, error),
        }
    } else {
        false
    };
    if let Err(error) = desktop::resolve(&mut args, offline_help) {
        return report_local_error(&args, desktop::with_setup_guidance(error));
    }
    if matches!(
        args.command,
        args::Command::Operation(_) | args::Command::Help { .. }
    ) {
        return operations::run(&args, default_vault).await;
    }
    let Some(command) = content else {
        return match mcp::run(&args).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => report_local_error(&args, error),
        };
    };
    let request = ContentRequest {
        api_version: CONTENT_API_MAJOR,
        request_id: Uuid::new_v4(),
        command,
    };
    let reply = match client::execute(&args, &request).await {
        Ok(reply) => reply,
        Err(error) => ContentReply {
            api_version: CONTENT_API_MAJOR,
            request_id: request.request_id,
            outcome: ContentOutcome::Error { error },
        },
    };
    write_content(&reply, args.json)
}

fn report_local_error(args: &args::Cli, error: ContentError) -> ExitCode {
    if matches!(args.command, args::Command::Mcp { .. }) {
        // MCP stdout is exclusively reserved for protocol frames.
        let _ = writeln!(io::stderr(), "{}", error.message);
        return ExitCode::from(errors::exit_code(error.code));
    }
    write_content(
        &ContentReply {
            api_version: CONTENT_API_MAJOR,
            request_id: Uuid::new_v4(),
            outcome: ContentOutcome::Error { error },
        },
        args.json,
    )
}

fn write_content(reply: &ContentReply, json: bool) -> ExitCode {
    let code = match &reply.outcome {
        ContentOutcome::Ok { .. } => 0,
        ContentOutcome::Error { error } => errors::exit_code(error.code),
    };
    match output::write(reply, json) {
        Ok(()) => ExitCode::from(code),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(_) => {
            use std::io::Write;
            let _ = writeln!(std::io::stderr(), "Cannot write CLI output");
            ExitCode::from(7)
        }
    }
}
