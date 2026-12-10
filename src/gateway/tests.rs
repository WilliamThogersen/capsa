use super::*;
use crate::core::vault::{Confirm, Memory, Vault};
use std::io::{Read as _, Write as _};

const SECRET: &str = "real-secret-42";

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn fake_upstream() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let request = http::read_request(&mut stream).unwrap();
            if request.target.contains("unauthorized") {
                http::write_json(&mut stream, 401, &serde_json::json!({ "auth": request.header("authorization") })).unwrap();
                continue;
            }
            let times = if request.target.contains("big") { 400 } else { 1 };
            let body = serde_json::json!({
                "auth": request.header("authorization"),
                "path": request.target,
                "method": request.method,
                "echo": format!("you sent {SECRET}"),
                "body": String::from_utf8_lossy(&request.body),
                "more": format!("{SECRET} ").repeat(times),
            });
            http::write_json(&mut stream, 200, &body).unwrap();
        }
    });
    port
}

fn hub_with(confirm: Confirm, paths: Vec<String>) -> (Arc<Hub>, String) {
    let upstream = fake_upstream();
    let hub = Arc::new(Hub::new(Vault::default(), Box::new(Memory::default()), crate::core::requests::Requests::open(None), None, free_port()));
    let key = Key {
        name: "demo".into(),
        upstream: format!("http://127.0.0.1:{upstream}"),
        secret: SECRET.into(),
        header: "Authorization".into(),
        format: "Bearer {}".into(),
        query: None,
        methods: Vec::new(),
        paths,
        confirm,
        auth: crate::core::vault::Auth::Static,
        created_at: 0,
    };
    hub.change(|v| v.put_key(key, None)).unwrap();
    let token = hub.change(|v| v.add_client("test", vec!["demo".into()], 0)).unwrap();
    start(Arc::clone(&hub)).unwrap();
    (hub, token)
}

fn call(hub: &Hub, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).proxy(None).build().into();
    let url = format!("http://127.0.0.1:{}{path}", hub.port);
    let mut request = ureq::http::Request::builder().method(method).uri(url);
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    let mut response = agent.run(request.body(ureq::SendBody::none()).unwrap()).unwrap();
    (response.status().as_u16(), response.body_mut().read_to_string().unwrap())
}

fn raw(hub: &Hub, head: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", hub.port)).unwrap();
    stream.write_all(head.as_bytes()).unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn a_known_client_reaches_the_upstream_with_the_real_key() {
    let (hub, token) = hub_with(Confirm::Never, Vec::new());
    let (status, body) = call(&hub, "GET", "/demo/v1/items?x=1", Some(&token));
    assert_eq!(status, 200);
    assert!(body.contains("\"auth\": \"Bearer [capsa:demo]\""), "{body}");
    assert!(body.contains("\"path\": \"/v1/items?x=1\""), "{body}");
    assert!(body.contains("you sent [capsa:demo]"));
    assert!(!body.contains(SECRET));
    let entry = hub.activity.recent().into_iter().next().unwrap();
    assert_eq!((entry.client.as_str(), entry.status, entry.outcome), ("test", Some(200), Outcome::Sent));
}

#[test]
fn unknown_or_missing_tokens_are_refused() {
    let (hub, _) = hub_with(Confirm::Never, Vec::new());
    assert_eq!(call(&hub, "GET", "/demo/x", None).0, 401);
    assert_eq!(call(&hub, "GET", "/demo/x", Some("capsa_0000")).0, 401);
    assert_eq!(hub.activity.recent().first().unwrap().outcome, Outcome::Denied);
}

#[test]
fn rules_of_the_key_are_enforced() {
    let (hub, token) = hub_with(Confirm::Never, vec!["/v1/items".into()]);
    assert_eq!(call(&hub, "GET", "/demo/v1/items/3", Some(&token)).0, 200);
    assert_eq!(call(&hub, "GET", "/demo/v1/admin", Some(&token)).0, 403);
    assert_eq!(call(&hub, "GET", "/demo/v1/items/%2e%2e/admin", Some(&token)).0, 403);
    assert_eq!(call(&hub, "GET", "/other/x", Some(&token)).0, 404);
}

#[test]
fn a_confirmed_key_waits_for_an_answer() {
    let (hub, token) = hub_with(Confirm::Writes, Vec::new());
    assert_eq!(call(&hub, "GET", "/demo/x", Some(&token)).0, 200);
    let answering = Arc::clone(&hub);
    let answerer = std::thread::spawn(move || {
        let ask = (0..500).find_map(|_| {
            std::thread::sleep(Duration::from_millis(5));
            answering.approvals.waiting().into_iter().next()
        });
        let ask = ask.unwrap();
        assert_eq!((ask.method.as_str(), ask.url.as_str()), ("POST", "/x"));
        answering.approvals.answer(ask.id, false);
    });
    assert_eq!(call(&hub, "POST", "/demo/x", Some(&token)).0, 403);
    answerer.join().unwrap();
}

#[test]
fn web_pages_and_foreign_hosts_are_refused() {
    let (hub, token) = hub_with(Confirm::Never, Vec::new());
    let port = hub.port;
    let from_page = raw(&hub, &format!("GET /demo/x HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://evil.example\r\nCapsa-Token: {token}\r\n\r\n"));
    assert!(from_page.starts_with("HTTP/1.1 403"), "{from_page}");
    let rebound = raw(&hub, &format!("GET /demo/x HTTP/1.1\r\nHost: evil.example:{port}\r\nCapsa-Token: {token}\r\n\r\n"));
    assert!(rebound.starts_with("HTTP/1.1 421"), "{rebound}");
}

#[test]
fn control_paths_answer_without_secrets() {
    let (hub, token) = hub_with(Confirm::Never, Vec::new());
    let status = call(&hub, "GET", "/_capsa/status", None);
    assert_eq!(status.0, 200);
    let keys = raw(&hub, &format!("GET /_capsa/keys HTTP/1.1\r\nHost: localhost:{}\r\nCapsa-Token: {token}\r\n\r\n", hub.port));
    assert!(keys.contains("\"baseUrl\""), "{keys}");
    assert!(!keys.contains(SECRET));
    let body = r#"{"name":"github","upstream":"https://api.github.com","why":"PRs"}"#;
    let asked = raw(&hub, &format!("POST /_capsa/requests HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", hub.port, body.len()));
    assert!(asked.starts_with("HTTP/1.1 202"), "{asked}");
    assert_eq!(hub.requests.list().first().unwrap().name, "github");
}

#[test]
fn the_cli_client_and_mcp_call_through_the_gateway() {
    let (hub, token) = hub_with(Confirm::Never, Vec::new());
    let gateway = crate::cli::client::Gateway::new(hub.port, Some(token));
    let keys = gateway.keys().unwrap();
    assert_eq!(keys.first().map(|k| k.name.as_str()), Some("demo"));
    let call = crate::cli::client::Call { key: "demo".into(), method: "POST".into(), path: "v1/run".into(), body: Some(b"{}".to_vec()), headers: Vec::new() };
    let reply = gateway.call(&call).unwrap();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.to_json()["auth"], "Bearer [capsa:demo]");
    let message = serde_json::json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": "call", "arguments": { "key": "demo", "path": "/x", "body": { "a": 1 } } } });
    let answer = crate::cli::mcp::handle(&gateway, &message).unwrap();
    let text = answer["result"]["content"][0]["text"].as_str().unwrap().to_string();
    assert_eq!(answer["result"]["isError"], false, "{text}");
    assert!(text.starts_with("HTTP 200"), "{text}");
    assert!(text.contains("\"method\": \"POST\""), "{text}");
    assert!(!text.contains(SECRET));
}

#[test]
fn a_probe_reaches_the_upstream_and_hides_the_key() {
    let (hub, _) = hub_with(Confirm::Always, vec!["/nothing".into()]);
    let key = hub.vault().key("demo").cloned().unwrap();
    let probed = crate::gateway::probe::probe(&key);
    assert_eq!(probed.status, Some(200));
    assert_eq!(probed.path, "/");
    assert!(probed.body.contains("Bearer [capsa:demo]"), "{}", probed.body);
    assert!(!probed.body.contains(SECRET));
    assert_eq!(probed.verdict(), "The key works.");
}

fn post(hub: &Hub, path: &str, token: &str, body: &str) -> String {
    let head = format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nCapsa-Token: {token}\r\nContent-Length: {}\r\n\r\n{body}", hub.port, body.len());
    raw(hub, &head)
}

#[test]
fn the_response_preview_is_recorded_without_the_secret() {
    let (hub, token) = hub_with(Confirm::Never, Vec::new());
    let reply = post(&hub, "/demo/v1/run?q=1", &token, &format!("{{\"leak\":\"{SECRET}\"}}"));
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    let entry = hub.activity.recent().into_iter().next().unwrap();
    assert!(entry.response.contains("you sent [capsa:demo]"), "{}", entry.response);
    assert!(entry.response.contains("\"path\": \"/v1/run?q=1\""), "{}", entry.response);
    assert!(!entry.response.ends_with("..."));
    assert_eq!(entry.request, "{\"leak\":\"[capsa:demo]\"}");
    assert_eq!(entry.query, "q=1");
    for text in [&entry.response, &entry.request, &entry.query] {
        assert!(!text.contains(SECRET));
        assert!(!text.contains(&token));
    }
}

#[test]
fn a_long_response_preview_is_cut_at_the_limit() {
    let (hub, token) = hub_with(Confirm::Never, Vec::new());
    let (status, body) = call(&hub, "GET", "/demo/big", Some(&token));
    assert_eq!(status, 200);
    assert!(body.len() > 2 * crate::core::activity::PREVIEW_BYTES);
    let entry = hub.activity.recent().into_iter().next().unwrap();
    let shown = entry.response.strip_suffix("...").unwrap();
    assert!(shown.len() <= crate::core::activity::PREVIEW_BYTES);
    assert!(shown.len() > crate::core::activity::PREVIEW_BYTES - 4);
    assert!(body.starts_with(shown));
    assert!(shown.contains("[capsa:demo]"));
    assert!(!entry.response.contains(SECRET));
}

#[test]
fn a_refused_call_keeps_the_request_and_no_response() {
    let (hub, _) = hub_with(Confirm::Never, Vec::new());
    let reply = post(&hub, "/demo/v1/run", "capsa_0000", &format!("secret {SECRET}"));
    assert!(reply.starts_with("HTTP/1.1 401"), "{reply}");
    let entry = hub.activity.recent().into_iter().next().unwrap();
    assert_eq!(entry.outcome, Outcome::Denied);
    assert_eq!(entry.request, "secret [capsa:demo]");
    assert!(entry.response.is_empty());
}

#[test]
fn an_agent_sets_up_a_key_and_capsa_records_who_asked() {
    let (hub, token) = hub_with(Confirm::Never, Vec::new());
    let gateway = crate::cli::client::Gateway::new(hub.port, Some(token));
    let setup = serde_json::json!({ "name": "linear", "upstream": "https://api.linear.app", "why": "Read issues", "format": "{}", "methods": ["POST"], "paths": ["/graphql"], "where_to_find": "Settings > API" });
    let reply = gateway.request_key(&setup).unwrap();
    assert_eq!(reply["requested"], "linear");
    let request = hub.requests.list().into_iter().next().unwrap();
    assert_eq!(request.client, "test");
    assert_eq!(request.format, "{}");
    assert_eq!(request.paths, ["/graphql"]);
    assert_eq!(request.hint, "Settings > API");
    let anonymous = crate::cli::client::Gateway::new(hub.port, None);
    anonymous.request_key(&serde_json::json!({ "name": "other", "upstream": "https://a.example", "why": "x" })).unwrap();
    assert_eq!(hub.requests.list().into_iter().find(|r| r.name == "other").map(|r| r.client), Some(String::new()));
}

const CLIENT_ID: &str = "SWIA-client-1";

fn fake_token_endpoint(expires_in: u64, broken: bool) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let fetched = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&fetched);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let request = http::read_request(&mut stream).unwrap();
            let n = counter.fetch_add(1, Ordering::SeqCst) + 1;
            let sent: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
            let good = sent == serde_json::json!({ "grant_type": "client_credentials", "client_id": CLIENT_ID, "client_secret": SECRET });
            if broken || !good {
                http::write_json(&mut stream, 401, &serde_json::json!({ "error": format!("invalid client {SECRET}") })).unwrap();
                continue;
            }
            let reply = serde_json::json!({ "token_type": "Bearer", "expires_in": expires_in, "access_token": format!("access-token-{n}") });
            http::write_json(&mut stream, 200, &reply).unwrap();
        }
    });
    (port, fetched)
}

fn oauth_hub(expires_in: u64, broken: bool) -> (Arc<Hub>, String, Arc<AtomicUsize>) {
    let api = fake_upstream();
    let (token_port, fetched) = fake_token_endpoint(expires_in, broken);
    let hub = Arc::new(Hub::new(Vault::default(), Box::new(Memory::default()), crate::core::requests::Requests::open(None), None, free_port()));
    let key = Key {
        name: "shop".into(),
        upstream: format!("http://127.0.0.1:{api}/api"),
        secret: SECRET.into(),
        header: "Authorization".into(),
        format: "Bearer {}".into(),
        query: None,
        methods: Vec::new(),
        paths: Vec::new(),
        confirm: Confirm::Never,
        auth: crate::core::vault::Auth::ClientCredentials {
            token_url: format!("http://127.0.0.1:{token_port}/api/oauth/token"),
            client_id: CLIENT_ID.into(),
            token_format: crate::core::vault::TokenFormat::Json,
        },
        created_at: 0,
    };
    hub.change(|v| v.put_key(key, None)).unwrap();
    let token = hub.change(|v| v.add_client("test", vec!["shop".into()], 0)).unwrap();
    start(Arc::clone(&hub)).unwrap();
    (hub, token, fetched)
}

fn assert_nothing_leaks(hub: &Hub, texts: &[&str]) {
    let entries = hub.activity.recent();
    let logged = entries.iter().flat_map(|e| [&e.note, &e.query, &e.request, &e.response]);
    for text in texts.iter().copied().chain(logged.map(String::as_str)) {
        assert!(!text.contains(SECRET), "{text}");
        assert!(!text.contains("access-token-"), "{text}");
    }
}

#[test]
fn a_client_credentials_token_is_fetched_once_and_cached() {
    let (hub, token, fetched) = oauth_hub(600, false);
    let (status, first) = call(&hub, "GET", "/shop/_info/version", Some(&token));
    assert_eq!(status, 200, "{first}");
    assert!(first.contains("\"auth\": \"Bearer [capsa:shop]\""), "{first}");
    assert!(first.contains("\"path\": \"/api/_info/version\""), "{first}");
    let reply = post(&hub, "/shop/product?filter=access-token-1", &token, "{\"guess\":\"access-token-1\"}");
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    assert_eq!(fetched.load(Ordering::SeqCst), 1);
    assert_nothing_leaks(&hub, &[&first, &reply]);
    let entry = hub.activity.recent().into_iter().next().unwrap();
    assert_eq!(entry.request, "{\"guess\":\"[capsa:shop]\"}");
    assert_eq!(entry.query, "filter=[capsa:shop]");
}

#[test]
fn an_expired_token_is_fetched_again() {
    let (hub, token, fetched) = oauth_hub(0, false);
    assert_eq!(call(&hub, "GET", "/shop/a", Some(&token)).0, 200);
    let (status, body) = call(&hub, "GET", "/shop/b", Some(&token));
    assert_eq!(status, 200);
    assert_eq!(fetched.load(Ordering::SeqCst), 2);
    assert_nothing_leaks(&hub, &[&body]);
}

#[test]
fn a_401_drops_the_cached_token_without_a_retry() {
    let (hub, token, fetched) = oauth_hub(600, false);
    let (status, body) = call(&hub, "GET", "/shop/unauthorized", Some(&token));
    assert_eq!(status, 401);
    assert_eq!(fetched.load(Ordering::SeqCst), 1);
    assert_eq!(call(&hub, "GET", "/shop/a", Some(&token)).0, 200);
    assert_eq!(fetched.load(Ordering::SeqCst), 2);
    assert_nothing_leaks(&hub, &[&body]);
}

#[test]
fn a_failing_token_endpoint_gives_a_502_that_names_it_without_secrets() {
    let (hub, token, _) = oauth_hub(600, true);
    let (status, body) = call(&hub, "GET", "/shop/a", Some(&token));
    assert_eq!(status, 502, "{body}");
    let key = hub.vault().key("shop").cloned().unwrap();
    let crate::core::vault::Auth::ClientCredentials { token_url, .. } = &key.auth else { panic!("not client credentials") };
    assert!(body.contains(&format!("getting an access token from {token_url}")), "{body}");
    assert!(body.contains("answered 401"), "{body}");
    assert!(body.contains("invalid client [capsa:shop]"), "{body}");
    let entry = hub.activity.recent().into_iter().next().unwrap();
    assert_eq!((entry.outcome, entry.status), (Outcome::Failed, None));
    assert_nothing_leaks(&hub, &[&body]);
}

#[test]
fn a_probe_fetches_a_token_first() {
    let (hub, _, fetched) = oauth_hub(600, false);
    let key = hub.vault().key("shop").cloned().unwrap();
    let probed = crate::gateway::probe::probe(&key);
    assert_eq!(probed.status, Some(200), "{}", probed.body);
    assert_eq!(probed.path, "/");
    assert!(probed.body.contains("Bearer [capsa:shop]"), "{}", probed.body);
    assert!(!probed.body.contains(SECRET) && !probed.body.contains("access-token-"));
    assert_eq!(fetched.load(Ordering::SeqCst), 1);
}
