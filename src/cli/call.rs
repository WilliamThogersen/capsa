use crate::cli::client::{Call, Gateway};
use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};
use std::io::Read as _;

const MAX_DATA: u64 = 32 * 1024 * 1024;

pub fn parse(words: &[&str]) -> Result<Call> {
    let mut positional = Vec::new();
    let mut method = None;
    let mut data = None;
    let mut headers = Vec::new();
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        match *word {
            "-X" | "--method" => method = Some(rest.next().context("-X needs a method, like POST")?.to_ascii_uppercase()),
            "-d" | "--data" => data = Some(read_data(rest.next().context("-d needs data, @file or @-")?)?),
            "-H" | "--header" => headers.push(header(rest.next().context("-H needs \"Name: value\"")?)?),
            flag if flag.starts_with('-') && flag.len() > 1 => bail!("unknown option {flag}"),
            value => positional.push(value.to_string()),
        }
    }
    let [key, path] = positional.as_slice() else { bail!("usage: capsa call <key> <path> [-X METHOD] [-d JSON|@file|@-] [-H \"Name: value\"]") };
    if data.as_ref().is_some_and(|d: &Vec<u8>| serde_json::from_slice::<Value>(d).is_ok()) && !headers.iter().any(|(n, _): &(String, String)| n.eq_ignore_ascii_case("content-type")) {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    let method = method.unwrap_or_else(|| if data.is_some() { "POST".into() } else { "GET".into() });
    Ok(Call { key: key.clone(), method, path: path.clone(), body: data, headers })
}

fn header(text: &str) -> Result<(String, String)> {
    let (name, value) = text.split_once(':').context("a header is \"Name: value\"")?;
    ensure!(!name.trim().is_empty(), "a header needs a name");
    Ok((name.trim().to_string(), value.trim().to_string()))
}

fn read_data(arg: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    match arg.strip_prefix('@') {
        Some("-") => {
            std::io::stdin().take(MAX_DATA).read_to_end(&mut out)?;
        }
        Some(file) => {
            std::fs::File::open(file).with_context(|| format!("reading {file}"))?.take(MAX_DATA).read_to_end(&mut out)?;
        }
        None => out = arg.as_bytes().to_vec(),
    }
    Ok(out)
}

pub fn run(gateway: &Gateway, words: &[&str]) -> Result<Value> {
    let call = parse(words)?;
    let reply = gateway.call(&call)?;
    let value = reply.to_json();
    if reply.ok() {
        return Ok(value);
    }
    let reason = value.get("error").and_then(Value::as_str).map(|e| e.trim_start_matches("capsa: ").to_string());
    bail!("{}", reason.unwrap_or_else(|| json!({ "status": reply.status, "body": value }).to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_call_is_a_get() {
        let call = parse(&["github", "/user"]).unwrap();
        assert_eq!((call.key.as_str(), call.method.as_str(), call.path.as_str()), ("github", "GET", "/user"));
        assert!(call.body.is_none());
    }

    #[test]
    fn data_makes_a_json_post() {
        let call = parse(&["monday", "/", "-d", r#"{"query":"{ me { name } }"}"#, "-H", "API-Version: 2024-10"]).unwrap();
        assert_eq!(call.method, "POST");
        assert!(call.headers.contains(&("Content-Type".to_string(), "application/json".to_string())));
        assert!(call.headers.contains(&("API-Version".to_string(), "2024-10".to_string())));
        let put = parse(&["k", "/x", "-X", "put", "-d", "plain"]).unwrap();
        assert_eq!(put.method, "PUT");
        assert!(put.headers.is_empty());
    }

    #[test]
    fn bad_calls_say_how() {
        assert!(parse(&["github"]).is_err());
        assert!(parse(&["github", "/user", "--nope"]).is_err());
        assert!(parse(&["github", "/user", "-H", "nocolon"]).is_err());
    }
}
