use crate::core::requests::Incoming as KeyRequest;
use crate::core::vault::find_token;
use crate::core::{Hub, now_ms};
use crate::gateway::http::{self, Incoming};
use serde_json::json;
use std::io::Write;

pub fn handle(hub: &Hub, request: &Incoming, w: &mut impl Write) {
    let path = crate::core::policy::split_target(&request.target).0;
    let _ = match (request.method.as_str(), path) {
        ("GET", "/_capsa/status") => status(hub, w),
        ("GET", "/_capsa/keys") => keys(hub, request, w),
        ("POST", "/_capsa/requests") => ask_for_key(hub, request, w),
        _ => http::write_error(w, 404, "unknown Capsa path; use /_capsa/status, /_capsa/keys or /_capsa/requests"),
    };
}

fn status(hub: &Hub, w: &mut impl Write) -> std::io::Result<()> {
    let vault = hub.vault();
    let body = json!({
        "capsa": env!("CARGO_PKG_VERSION"),
        "gateway": format!("http://127.0.0.1:{}", hub.port),
        "keys": vault.keys.len(),
        "clients": vault.clients.len(),
        "waiting": hub.approvals.waiting().len(),
    });
    drop(vault);
    http::write_json(w, 200, &body)
}

fn keys(hub: &Hub, request: &Incoming, w: &mut impl Write) -> std::io::Result<()> {
    let token = request.header("capsa-token").or_else(|| request.header("authorization")).and_then(find_token);
    let vault = hub.vault();
    let Some(client) = token.and_then(|t| vault.client_by_token(t)) else {
        drop(vault);
        return http::write_error(w, 401, "send a known client token in the Capsa-Token header");
    };
    let list: Vec<serde_json::Value> = vault
        .keys
        .iter()
        .filter(|k| client.keys.contains(&k.name))
        .map(|k| {
            json!({
                "name": k.name,
                "baseUrl": hub.base_url(&k.name),
                "upstream": k.upstream,
                "tokenIn": k.query.as_ref().map_or_else(|| format!("header {}", k.header), |q| format!("query parameter {q}")),
                "methods": k.methods,
                "paths": k.paths,
                "confirm": k.confirm,
            })
        })
        .collect();
    let body = json!({ "client": client.name, "keys": list });
    drop(vault);
    http::write_json(w, 200, &body)
}

fn ask_for_key(hub: &Hub, request: &Incoming, w: &mut impl Write) -> std::io::Result<()> {
    let json_body = request.header("content-type").is_some_and(|t| t.to_ascii_lowercase().starts_with("application/json"));
    if !json_body {
        return http::write_error(w, 415, "send the request as application/json");
    }
    let parsed: Result<KeyRequest, _> = serde_json::from_slice(&request.body);
    let incoming = match parsed {
        Ok(incoming) => incoming,
        Err(e) => return http::write_error(w, 400, &format!("expected {{\"name\", \"upstream\", \"why\", ...}}: {e}")),
    };
    let name = incoming.name.clone();
    let token = request.header("capsa-token").or_else(|| request.header("authorization")).and_then(find_token);
    let client = token.and_then(|t| hub.vault().client_by_token(t).map(|c| c.name.clone())).unwrap_or_default();
    match hub.requests.add(incoming, &client, now_ms()) {
        Ok(()) => http::write_json(
            w,
            202,
            &json!({ "requested": name, "next": "Capsa shows the setup to the user, who pastes the key and allows it for you. Tell the user to look at Capsa, then call list_keys again." }),
        ),
        Err(e) => http::write_error(w, 400, &format!("{e:#}")),
    }
}
