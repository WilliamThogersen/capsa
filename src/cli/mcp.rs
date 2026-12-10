use crate::cli::client::{Call, Gateway};
use anyhow::{Context as _, Result};
use serde_json::{Value, json};
use std::io::{BufRead as _, Write as _};

const PROTOCOL: &str = "2025-06-18";
const MAX_TEXT: usize = 200_000;
const INSTRUCTIONS: &str = "Capsa holds the user's API keys. Use list_keys to see which APIs you may call, then call to make a request: Capsa adds the key, you never see it. \
A refusal is the user's rule or answer: do not work around it. For an API with no key, use request_key with the full setup; the user only pastes the key and allows it, then call list_keys again.";

pub fn serve(gateway: &Gateway) -> Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle(gateway, &message),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("parse error: {e}") } })),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

pub fn handle(gateway: &Gateway, message: &Value) -> Option<Value> {
    let id = message.get("id").cloned()?;
    let method = message.get("method").and_then(Value::as_str).unwrap_or_default();
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    let result = match method {
        "initialize" => Ok(initialize(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => Ok(call_tool(gateway, &params)),
        _ => Err(json!({ "code": -32601, "message": format!("unknown method {method}") })),
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    })
}

fn initialize(params: &Value) -> Value {
    let version = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "capsa", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "list_keys",
            "description": "The API keys this client may use: name, upstream URL and rules.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "call",
            "description": "Call an API through Capsa. Capsa adds the real key for `key` and sends the request to that key's upstream plus `path`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string", "description": "Key name from list_keys" },
                    "path": { "type": "string", "description": "Path and query after the upstream URL, like /user or /v1/messages" },
                    "method": { "type": "string", "description": "HTTP method; GET by default, POST when a body is given" },
                    "body": { "description": "JSON value sent as application/json, or a string sent as is" },
                    "headers": { "type": "object", "additionalProperties": { "type": "string" } },
                },
                "required": ["key", "path"],
            },
        },
        {
            "name": "request_key",
            "description": "Set up a key Capsa does not have yet. Fill in everything you know about the API: how the key is sent, which methods and paths you need, and where the user finds the key. Capsa shows the setup to the user, who only pastes the key and allows it for you. Ask for the least you need.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Lower case name with digits and '-', like linear or shop-stage" },
                    "upstream": { "type": "string", "description": "https base URL of the API; calls go to upstream + path. Like https://api.linear.app or https://shop.example.dk/api" },
                    "why": { "type": "string", "description": "What you need it for, in one sentence the user reads" },
                    "header": { "type": "string", "description": "Header that carries the key. Default Authorization" },
                    "format": { "type": "string", "description": "Header value with {} where the key goes. Default \"Bearer {}\"; use \"{}\" for a bare key" },
                    "query": { "type": "string", "description": "Query parameter that carries the key instead of a header, like api_key" },
                    "methods": { "type": "array", "items": { "type": "string" }, "description": "Methods you need, like [\"GET\"]. Empty means all" },
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Path prefixes you need, like [\"/search/order\"]. Empty means all" },
                    "ask_first": { "type": "string", "enum": ["never", "writes", "always"], "description": "When the user must allow each call. Suggest writes for anything that changes data" },
                    "where_to_find": { "type": "string", "description": "Where the user creates or finds the key, like Settings > System > Integrations" },
                    "login": { "type": "string", "enum": ["key", "client_credentials"], "description": "key: one secret sent on every call (default). client_credentials: OAuth2 with a client id and secret traded for a token at token_url, like the Shopware Admin API" },
                    "token_url": { "type": "string", "description": "For client_credentials: the token endpoint, like https://shop.example.dk/api/oauth/token" },
                },
                "required": ["name", "upstream", "why"],
            },
        },
    ])
}

fn call_tool(gateway: &Gateway, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let outcome = match name {
        "list_keys" => gateway.keys_json().map(|v| (true, pretty(&v))),
        "call" => call(gateway, &args),
        "request_key" => request_key(gateway, &args).map(|v| (true, pretty(&v))),
        _ => Ok((false, format!("unknown tool {name}"))),
    };
    let (ok, text) = outcome.unwrap_or_else(|e| (false, format!("{e:#}")));
    json!({ "content": [{ "type": "text", "text": cut(text) }], "isError": !ok })
}

fn text_arg<'a>(args: &'a Value, name: &str) -> Result<&'a str> {
    args.get(name).and_then(Value::as_str).with_context(|| format!("`{name}` is required"))
}

fn call(gateway: &Gateway, args: &Value) -> Result<(bool, String)> {
    let mut headers: Vec<(String, String)> = args.get("headers").and_then(Value::as_object).map_or_default(|h| h.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect());
    let body = match args.get("body") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone().into_bytes()),
        Some(value) => {
            if !headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("content-type")) {
                headers.push(("Content-Type".into(), "application/json".into()));
            }
            Some(serde_json::to_vec(value)?)
        }
    };
    let method = args.get("method").and_then(Value::as_str).map_or_else(|| if body.is_some() { "POST".to_string() } else { "GET".to_string() }, str::to_ascii_uppercase);
    let call = Call { key: text_arg(args, "key")?.to_string(), method, path: text_arg(args, "path")?.to_string(), body, headers };
    let reply = gateway.call(&call)?;
    Ok((reply.ok(), format!("HTTP {}\n{}", reply.status, pretty(&reply.to_json()))))
}

fn request_key(gateway: &Gateway, args: &Value) -> Result<Value> {
    text_arg(args, "name")?;
    text_arg(args, "upstream")?;
    gateway.request_key(args)
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn cut(text: String) -> String {
    if text.len() <= MAX_TEXT {
        return text;
    }
    let end = (0..=MAX_TEXT).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
    format!("{}\n[cut by Capsa: {} more bytes]", text.get(..end).unwrap_or_default(), text.len() - end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(message: &Value) -> Value {
        handle(&Gateway::new(1, None), message).unwrap()
    }

    #[test]
    fn it_answers_the_handshake_and_lists_its_tools() {
        let init = ask(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } }));
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "capsa");
        let list = ask(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["list_keys", "call", "request_key"]);
    }

    #[test]
    fn notifications_get_no_answer_and_unknown_methods_an_error() {
        assert!(handle(&Gateway::new(1, None), &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        assert_eq!(ask(&json!({ "jsonrpc": "2.0", "id": 3, "method": "nope" }))["error"]["code"], -32601);
    }

    #[test]
    fn a_tool_without_a_token_says_how_to_get_one() {
        let reply = ask(&json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "list_keys", "arguments": {} } }));
        assert_eq!(reply["result"]["isError"], true);
        assert!(reply["result"]["content"][0]["text"].as_str().unwrap().contains("CAPSA_TOKEN"));
    }

    #[test]
    fn long_answers_are_cut_on_a_character_boundary() {
        let long = "æ".repeat(MAX_TEXT);
        let out = cut(long);
        assert!(out.contains("[cut by Capsa"));
    }
}
