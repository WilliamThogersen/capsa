use crate::core::vault::Key;
use crate::gateway::http::Incoming;
use crate::gateway::oauth::{FETCH_TIMEOUT, Tokens};
use anyhow::{Context as _, Result};
use std::time::Duration;

const DROPPED_REQUEST: [&str; 12] =
    ["host", "connection", "keep-alive", "proxy-connection", "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade", "content-length", "accept-encoding", "capsa-token"];
pub const DROPPED_RESPONSE: [&str; 7] = ["connection", "keep-alive", "transfer-encoding", "content-length", "trailer", "upgrade", "proxy-authenticate"];
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const TOTAL_TIMEOUT: Duration = Duration::from_mins(30);

pub struct Upstream {
    agent: ureq::Agent,
    tokens: Tokens,
}

fn agent(total: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .allow_non_standard_methods(true)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(total))
        .user_agent(ureq::config::AutoHeaderValue::None)
        .accept_encoding(ureq::config::AutoHeaderValue::None)
        .build();
    ureq::Agent::new_with_config(config)
}

impl Upstream {
    pub fn new() -> Self {
        Self { agent: agent(TOTAL_TIMEOUT), tokens: Tokens::new(agent(FETCH_TIMEOUT)) }
    }

    pub fn credential(&self, key: &Key) -> Result<String> {
        self.tokens.credential(key)
    }

    pub fn cached_credential(&self, key: &Key) -> Option<String> {
        self.tokens.current(key)
    }

    pub fn forget_credential(&self, key: &Key) {
        self.tokens.forget(&key.name);
    }

    pub fn send(&self, key: &Key, credential: &str, request: &Incoming, path_and_query: &str) -> Result<ureq::http::Response<ureq::Body>> {
        let url = upstream_url(key, credential, path_and_query);
        let mut builder = ureq::http::Request::builder().method(request.method.as_str()).uri(url.as_str());
        for (name, value) in outgoing_headers(key, credential, &request.headers) {
            builder = builder.header(name, value);
        }
        let response = if request.body.is_empty() {
            self.agent.run(builder.body(ureq::SendBody::none()).context("building the request")?)
        } else {
            self.agent.run(builder.body(request.body.as_slice()).context("building the request")?)
        };
        response.with_context(|| format!("calling {}", key.upstream))
    }
}

pub fn upstream_url(key: &Key, credential: &str, path_and_query: &str) -> String {
    let base = key.upstream.trim_end_matches('/');
    let Some(param) = &key.query else { return format!("{base}{path_and_query}") };
    let (path, query) = crate::core::policy::split_target(path_and_query);
    let mut pairs: Vec<&str> = query.unwrap_or_default().split('&').filter(|p| !p.is_empty() && p.split('=').next() != Some(param.as_str())).collect();
    let secret = percent_encoding::utf8_percent_encode(credential, percent_encoding::NON_ALPHANUMERIC).to_string();
    let added = format!("{param}={secret}");
    pairs.push(&added);
    format!("{base}{path}?{}", pairs.join("&"))
}

pub fn outgoing_headers(key: &Key, credential: &str, headers: &[(String, String)]) -> Vec<(String, String)> {
    let inject = key.query.is_none().then_some(key.header.as_str());
    let mut out: Vec<(String, String)> = headers
        .iter()
        .filter(|(name, _)| {
            let lower = name.to_ascii_lowercase();
            !DROPPED_REQUEST.contains(&lower.as_str()) && inject.is_none_or(|h| !h.eq_ignore_ascii_case(name))
        })
        .cloned()
        .collect();
    if let Some(header) = inject {
        out.push((header.to_string(), key.header_value(credential)));
    }
    out.push(("Accept-Encoding".to_string(), "identity".to_string()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::vault::Confirm;

    fn key(query: Option<&str>) -> Key {
        Key {
            name: "k".into(),
            upstream: "https://api.example.com/v1/".into(),
            secret: "s3cr3t/x".into(),
            header: "Authorization".into(),
            format: "Bearer {}".into(),
            query: query.map(Into::into),
            methods: Vec::new(),
            paths: Vec::new(),
            confirm: Confirm::Never,
            auth: crate::core::vault::Auth::Static,
            created_at: 0,
        }
    }

    #[test]
    fn the_secret_replaces_the_token_header() {
        let headers = vec![
            ("Host".to_string(), "127.0.0.1:7878".to_string()),
            ("authorization".to_string(), "Bearer capsa_abc".to_string()),
            ("Capsa-Token".to_string(), "capsa_abc".to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Accept-Encoding".to_string(), "gzip".to_string()),
        ];
        let out = outgoing_headers(&key(None), "s3cr3t/x", &headers);
        assert!(out.contains(&("Authorization".to_string(), "Bearer s3cr3t/x".to_string())));
        assert!(out.contains(&("Content-Type".to_string(), "application/json".to_string())));
        assert!(out.contains(&("Accept-Encoding".to_string(), "identity".to_string())));
        assert!(!out.iter().any(|(_, v)| v.contains("capsa_")));
        assert!(!out.iter().any(|(n, _)| n.eq_ignore_ascii_case("host")));
        assert_eq!(out.iter().filter(|(n, _)| n.eq_ignore_ascii_case("authorization")).count(), 1);
    }

    #[test]
    fn a_query_key_goes_in_the_url() {
        assert_eq!(upstream_url(&key(None), "s3cr3t/x", "/models?a=1"), "https://api.example.com/v1/models?a=1");
        assert_eq!(upstream_url(&key(Some("key")), "s3cr3t/x", "/models?key=capsa_x&a=1"), "https://api.example.com/v1/models?a=1&key=s3cr3t%2Fx");
        assert_eq!(upstream_url(&key(Some("key")), "s3cr3t/x", "/models"), "https://api.example.com/v1/models?key=s3cr3t%2Fx");
    }
}
