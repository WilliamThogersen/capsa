mod app;
mod cli;
mod connect;
mod core;
mod gateway;
mod ui;

use std::process::ExitCode;
use std::sync::Arc;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = match core::app_dir() {
        Ok(dir) => dir,
        Err(e) => return fail(&format!("{e:#}")),
    };
    let settings = core::Settings::load(&dir);
    if !args.is_empty() {
        if matches!(args.first().map(String::as_str), Some("help" | "--help" | "-h")) {
            write_stdout(cli::help_text());
            return ExitCode::SUCCESS;
        }
        return match cli::run(&args, settings.port) {
            Ok(cli::Output::Json(value)) => {
                write_stdout(&serde_json::to_string_pretty(&value).unwrap_or_default());
                ExitCode::SUCCESS
            }
            Ok(cli::Output::Code(code)) => code,
            Err(e) => fail(&format!("{e:#}")),
        };
    }
    let offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    let accounts = match core::vault::Keychain::from_env() {
        Ok(accounts) => accounts,
        Err(e) => return fail(&format!("{e:#}")),
    };
    let hub = match core::Hub::open(&dir, Box::new(accounts.vault), Box::new(accounts.requests), settings.port) {
        Ok(hub) => Arc::new(hub),
        Err(e) => return fail(&format!("{e:#}")),
    };
    let gateway = gateway::start(Arc::clone(&hub)).map(|_| ()).map_err(|e| format!("{e:#}"));
    app::run(app::Start { hub, gateway_error: gateway.err(), offset, dir, settings });
    ExitCode::SUCCESS
}

fn fail(message: &str) -> ExitCode {
    write_stderr(&serde_json::json!({ "error": format!("capsa: {message}") }).to_string());
    ExitCode::FAILURE
}

#[expect(clippy::print_stderr, reason = "errors of the command line go to stderr as JSON")]
fn write_stderr(text: &str) {
    eprintln!("{text}");
}

#[expect(clippy::print_stdout, reason = "the result of a command line run is its JSON on stdout")]
fn write_stdout(text: &str) {
    println!("{text}");
}
