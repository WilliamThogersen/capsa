use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};
use std::time::Duration;

const HELP: &str = "capsa: a local key gateway. Run `capsa` without arguments to open the app.

  capsa status                                   is the gateway running, and on which port
  capsa keys                                     the keys this client may use (needs CAPSA_TOKEN)
  capsa request <name> --upstream <url> --why <text>
                                                 ask the user to add a key; it shows up in the app
  capsa version

Call an API through Capsa: http://127.0.0.1:<port>/<key>/<path>, with the client token in the
Capsa-Token header, or as the API key an SDK sends (Authorization: Bearer capsa_...).";

pub fn run(args: &[String], port: u16) -> Result<Value> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["status"] => get(port, "/_capsa/status", None),
        ["keys"] => get(port, "/_capsa/keys", std::env::var("CAPSA_TOKEN").ok().as_deref()),
        ["request", name, rest @ ..] => request(port, name, rest),
        ["version" | "--version" | "-V"] => Ok(json!({ "capsa": env!("CARGO_PKG_VERSION") })),
        ["help" | "--help" | "-h"] => Ok(json!({ "help": HELP })),
        _ => bail!("unknown command; run `capsa help`"),
    }
}

pub fn help_text() -> &'static str {
    HELP
}

fn flag<'a>(rest: &[&'a str], name: &str) -> Option<&'a str> {
    rest.iter().position(|w| *w == name).and_then(|ix| rest.get(ix + 1)).copied()
}

fn request(port: u16, name: &str, rest: &[&str]) -> Result<Value> {
    let upstream = flag(rest, "--upstream").context("--upstream <url> is required, like https://api.github.com")?;
    let why = flag(rest, "--why").unwrap_or_default();
    let body = json!({ "name": name, "upstream": upstream, "why": why });
    let response = agent().post(&format!("http://127.0.0.1:{port}/_capsa/requests")).header("Content-Type", "application/json").send(body.to_string());
    read(response)
}

fn get(port: u16, path: &str, token: Option<&str>) -> Result<Value> {
    let mut call = agent().get(&format!("http://127.0.0.1:{port}{path}"));
    if let Some(token) = token {
        call = call.header("Capsa-Token", token);
    }
    read(call.call())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().http_status_as_error(false).proxy(None).timeout_global(Some(Duration::from_secs(10))).build().into()
}

fn read(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value> {
    let mut response = response.map_err(|e| anyhow::anyhow!("Capsa is not running ({e}); open the Capsa app"))?;
    let ok = response.status().is_success();
    let value: Value = response.body_mut().read_json().context("Capsa answered with something that is not JSON")?;
    if ok {
        return Ok(value);
    }
    let message = value.get("error").and_then(Value::as_str).unwrap_or("Capsa refused the request");
    bail!("{}", message.trim_start_matches("capsa: "))
}
