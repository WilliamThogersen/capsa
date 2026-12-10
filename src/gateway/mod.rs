mod control;
mod forward;
pub mod http;
mod oauth;
mod preview;
pub mod probe;

use crate::core::activity::{Entry, Outcome};
use crate::core::approvals::{self, Answer};
use crate::core::redact::{RedactingReader, Redactor};
use crate::core::vault::{Key, find_token};
use crate::core::{Hub, now_ms, policy};
use anyhow::{Context as _, Result};
use http::Incoming;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub const MAX_CONNECTIONS: usize = 64;
const MAX_RESPONSE: u64 = 4 * 1024 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const WRITE_TIMEOUT: Duration = Duration::from_secs(120);

pub fn start(hub: Arc<Hub>) -> Result<SocketAddr> {
    let listener = TcpListener::bind(("127.0.0.1", hub.port)).with_context(|| format!("port {} on 127.0.0.1 is taken", hub.port))?;
    let addr = listener.local_addr()?;
    std::thread::Builder::new().name("capsa-gateway".into()).spawn(move || accept(&listener, &hub))?;
    Ok(addr)
}

fn accept(listener: &TcpListener, hub: &Arc<Hub>) {
    let upstream = Arc::new(forward::Upstream::new());
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if active.load(Ordering::Acquire) >= MAX_CONNECTIONS {
            let _ = http::write_error(&mut stream, 503, "too many requests at once");
            continue;
        }
        active.fetch_add(1, Ordering::AcqRel);
        let (hub, upstream, running) = (Arc::clone(hub), Arc::clone(&upstream), Arc::clone(&active));
        let spawned = std::thread::Builder::new().name("capsa-request".into()).spawn(move || {
            serve(&hub, &upstream, stream);
            running.fetch_sub(1, Ordering::AcqRel);
        });
        if spawned.is_err() {
            active.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

fn serve(hub: &Hub, upstream: &forward::Upstream, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));
    match http::read_request(&mut stream) {
        Ok(request) => handle(hub, upstream, &request, &mut stream),
        Err(e) => {
            let _ = http::write_error(&mut stream, 400, &format!("{e:#}"));
        }
    }
}

fn handle(hub: &Hub, upstream: &forward::Upstream, request: &Incoming, stream: &mut TcpStream) {
    if !host_allowed(request.header("host"), hub.port) {
        let _ = http::write_error(stream, 421, "the Host header must be 127.0.0.1 or localhost with Capsa's port");
        return;
    }
    if request.header("origin").is_some() {
        let _ = http::write_error(stream, 403, "Capsa does not take requests from web pages");
        return;
    }
    if request.target.starts_with("/_capsa/") {
        control::handle(hub, request, stream);
        return;
    }
    let started = Instant::now();
    let call = match authorize(hub, upstream, request) {
        Ok(call) => call,
        Err(refusal) => {
            log(hub, &refusal.call, None, Outcome::Denied, started, &refusal.message, "");
            let _ = http::write_error(stream, refusal.status, &refusal.message);
            return;
        }
    };
    if let Err(message) = confirm(hub, &call) {
        log(hub, &call, None, Outcome::Denied, started, message, "");
        let _ = http::write_error(stream, 403, message);
        return;
    }
    send(hub, upstream, request, &call, stream, started);
}

fn send(hub: &Hub, upstream: &forward::Upstream, request: &Incoming, call: &Call, stream: &mut TcpStream, started: Instant) {
    let Some(key) = &call.key else { return };
    let credential = match upstream.credential(key) {
        Ok(credential) => credential,
        Err(e) => {
            let message = redactor(key, "").text(&format!("{e:#}"));
            log(hub, call, None, Outcome::Failed, started, &message, "");
            let _ = http::write_error(stream, 502, &message);
            return;
        }
    };
    match upstream.send(key, &credential, request, &call.target) {
        Ok(response) => {
            let status = response.status().as_u16();
            if status == 401 {
                upstream.forget_credential(key);
            }
            let mut capture = preview::Capture::default();
            let relayed = relay(key, &credential, &request.method, response, stream, &mut capture);
            let shown = capture.text();
            match relayed {
                Ok(()) => log(hub, call, Some(status), Outcome::Sent, started, "", &shown),
                Err(e) => log(hub, call, Some(status), Outcome::Failed, started, &format!("{e:#}"), &shown),
            }
        }
        Err(e) => {
            let message = redactor(key, &credential).text(&format!("{e:#}"));
            log(hub, call, None, Outcome::Failed, started, &message, "");
            let _ = http::write_error(stream, 502, &message);
        }
    }
}

fn redactor(key: &Key, credential: &str) -> Redactor {
    Redactor::new(&[&key.secret, credential], &key.name)
}

fn host_allowed(host: Option<&str>, port: u16) -> bool {
    let Some(host) = host else { return false };
    ["127.0.0.1", "localhost", "[::1]"].iter().any(|name| host.eq_ignore_ascii_case(&format!("{name}:{port}")))
}

#[derive(Default)]
pub struct Call {
    client: String,
    key_name: String,
    key: Option<Key>,
    method: String,
    path: String,
    target: String,
    query: String,
    request: String,
}

struct Refusal {
    status: u16,
    message: String,
    call: Call,
}

fn split_key(target: &str) -> (&str, String) {
    let rest = target.strip_prefix('/').unwrap_or(target);
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (name, tail) = rest.split_at(end);
    let tail = if tail.starts_with('/') { tail.to_string() } else { format!("/{tail}") };
    (name, tail)
}

fn token_of<'a>(request: &'a Incoming, key: Option<&Key>, query: Option<&'a str>) -> Option<&'a str> {
    if let Some(token) = request.header("capsa-token").and_then(find_token) {
        return Some(token);
    }
    let in_place = key.and_then(|key| match &key.query {
        Some(param) => query?.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| n == param).and_then(|(_, v)| find_token(v)),
        None => request.header(&key.header).and_then(find_token),
    });
    in_place.or_else(|| request.headers.iter().find_map(|(_, value)| find_token(value)))
}

fn authorize(hub: &Hub, upstream: &forward::Upstream, request: &Incoming) -> Result<Call, Box<Refusal>> {
    let (name, target) = split_key(&request.target);
    let (path, query) = policy::split_target(&target);
    let vault = hub.vault();
    let key = vault.key(name).cloned();
    let cached = key.as_ref().and_then(|k| upstream.cached_credential(k)).unwrap_or_default();
    let hide = || key.as_ref().map(|k| redactor(k, &cached));
    let mut call = Call {
        key_name: name.to_string(),
        method: request.method.clone(),
        path: path.to_string(),
        target: target.clone(),
        query: preview::text(hide(), query.unwrap_or_default()),
        request: preview::body(hide(), &request.body),
        ..Call::default()
    };
    let refuse = |status: u16, message: String, call: Call| Err(Box::new(Refusal { status, message, call }));
    let Some(token) = token_of(request, key.as_ref(), query) else {
        return refuse(401, "no client token; send it in the Capsa-Token header".into(), call);
    };
    let Some(client) = vault.client_by_token(token) else {
        return refuse(401, "this client token is not known to Capsa".into(), call);
    };
    call.client.clone_from(&client.name);
    let Some(key) = key else {
        return refuse(404, format!("there is no key named {name}; ask for one with `capsa request {name} --upstream <url> --why <reason>`"), call);
    };
    if !client.keys.contains(&key.name) {
        return refuse(403, format!("client {} may not use key {}", client.name, key.name), call);
    }
    if let Err(e) = policy::check(&key, &request.method, path, query, &request.headers) {
        return refuse(403, format!("{e:#}"), call);
    }
    call.key = Some(key);
    Ok(call)
}

fn confirm(hub: &Hub, call: &Call) -> Result<(), &'static str> {
    let Some(key) = &call.key else { return Ok(()) };
    if !key.confirm.applies(&call.method) {
        return Ok(());
    }
    match hub.approvals.ask(&call.client, &key.name, &call.method, &call.target, now_ms(), approvals::WAIT) {
        Answer::Allowed => Ok(()),
        Answer::Denied => Err("denied in Capsa"),
        Answer::TimedOut => Err("nobody answered in Capsa within 2 minutes"),
        Answer::Busy => Err("too many requests are already waiting for an answer in Capsa"),
    }
}

fn relay(key: &Key, credential: &str, method: &str, response: ureq::http::Response<ureq::Body>, stream: &mut TcpStream, capture: &mut preview::Capture) -> Result<()> {
    let status = response.status().as_u16();
    let mut headers_redactor = redactor(key, credential);
    let mut headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .filter(|(name, _)| !forward::DROPPED_RESPONSE.contains(&name.as_str()))
        .map(|(name, value)| (name.as_str().to_string(), headers_redactor.text(&String::from_utf8_lossy(value.as_bytes()))))
        .collect();
    let bodiless = method.eq_ignore_ascii_case("HEAD") || matches!(status, 100..=199 | 204 | 304);
    if bodiless {
        http::write_head(stream, status, &headers)?;
        return Ok(());
    }
    headers.push(("Transfer-Encoding".into(), "chunked".into()));
    http::write_head(stream, status, &headers)?;
    let body = response.into_body().into_with_config().limit(MAX_RESPONSE).reader();
    let mut reader = RedactingReader::new(body, redactor(key, credential));
    while let Some(chunk) = reader.next_chunk()? {
        capture.add(&chunk);
        http::write_chunk(stream, &chunk)?;
    }
    http::write_last_chunk(stream)?;
    Ok(())
}

fn log(hub: &Hub, call: &Call, status: Option<u16>, outcome: Outcome, started: Instant, note: &str, response: &str) {
    hub.activity.push(Entry {
        at: now_ms(),
        client: call.client.clone(),
        key: call.key_name.clone(),
        method: call.method.clone(),
        path: call.path.clone(),
        status,
        outcome,
        ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        note: note.chars().take(300).collect(),
        query: call.query.clone(),
        request: call.request.clone(),
        response: response.to_string(),
    });
}

#[cfg(test)]
mod tests;
