mod call;
pub mod client;
pub mod mcp;
mod run;

use anyhow::{Context as _, Result, bail};
use client::Gateway;
use serde_json::{Value, json};
use std::process::ExitCode;

const HELP: &str = "capsa: a local key gateway. Run `capsa` without arguments to open the app.

  capsa call <key> <path> [-X METHOD] [-d JSON|@file|@-] [-H \"Name: value\"]
                                   call an API through Capsa; JSON out
  capsa run [--only a,b] -- <command> [args]
                                   run a program with SDK variables set (ANTHROPIC_BASE_URL, OPENAI_BASE_URL,
                                   CAPSA_<KEY>_URL, CAPSA_TOKEN)
  capsa mcp                        serve Capsa as an MCP server on stdin and stdout
  capsa keys                       the keys this client may use
  capsa request <name> --upstream <url> --why <text> [--header H] [--format \"Bearer {}\"] [--query P]
                [--methods GET,POST] [--paths /a,/b] [--ask never|writes|always] [--where <text>]
                [--login key|client_credentials --token-url <url>]
                                   set up a key; the user only pastes it and allows it in the app
  capsa status                     is the gateway running, and on which port
  capsa version

Every command but status, request and version needs CAPSA_TOKEN: the token of a client made in the Capsa app.";

pub enum Output {
    Json(Value),
    Code(ExitCode),
}

pub fn help_text() -> &'static str {
    HELP
}

pub fn run(args: &[String], port: u16) -> Result<Output> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let gateway = Gateway::from_env(port);
    let json = match words.as_slice() {
        ["status"] => gateway.status()?,
        ["keys"] => gateway.keys_json()?,
        ["call", rest @ ..] => call::run(&gateway, rest)?,
        ["run", rest @ ..] => return run::run(&gateway, rest).map(Output::Code),
        ["mcp"] => {
            mcp::serve(&gateway)?;
            return Ok(Output::Code(ExitCode::SUCCESS));
        }
        ["request", name, rest @ ..] => gateway.request_key(&request_setup(name, rest)?)?,
        ["version" | "--version" | "-V"] => json!({ "capsa": env!("CARGO_PKG_VERSION") }),
        _ => bail!("unknown command; run `capsa help`"),
    };
    Ok(Output::Json(json))
}

fn request_setup(name: &str, rest: &[&str]) -> Result<Value> {
    let upstream = flag(rest, "--upstream").context("--upstream <url> is required, like https://api.github.com")?;
    let list = |name: &str| flag(rest, name).map_or_default(|v| v.split(',').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>());
    let mut setup = json!({ "name": name, "upstream": upstream, "why": flag(rest, "--why").unwrap_or_default(), "methods": list("--methods"), "paths": list("--paths") });
    let optional = [("--header", "header"), ("--format", "format"), ("--query", "query"), ("--ask", "ask_first"), ("--where", "where_to_find"), ("--login", "login"), ("--token-url", "token_url")];
    for (option, field) in optional {
        if let (Some(value), Some(map)) = (flag(rest, option), setup.as_object_mut()) {
            map.insert(field.to_string(), json!(value));
        }
    }
    Ok(setup)
}

fn flag<'a>(rest: &[&'a str], name: &str) -> Option<&'a str> {
    rest.iter().position(|w| *w == name).and_then(|ix| rest.get(ix + 1)).copied()
}
