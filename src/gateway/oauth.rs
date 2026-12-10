use crate::core::redact::Redactor;
use crate::core::vault::{Auth, Key, MAX_KEYS, TokenFormat};
use anyhow::{Context as _, Result, anyhow, ensure};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::collections::HashMap;
use std::io::Read as _;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const EXPIRY_MARGIN_SECS: u64 = 30;
const DEFAULT_LIFETIME_SECS: u64 = 300;
const MAX_REPLY: u64 = 64 * 1024;
const MAX_ACCESS_TOKEN: usize = 8192;
const ERROR_SNIPPET: usize = 200;

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    #[serde(default)]
    expires_in: Option<u64>,
}

struct Cached {
    fingerprint: Vec<u8>,
    token: String,
    until: Instant,
}

pub struct Tokens {
    agent: ureq::Agent,
    cache: Mutex<HashMap<String, Cached>>,
}

impl Tokens {
    pub fn new(agent: ureq::Agent) -> Self {
        Self { agent, cache: Mutex::new(HashMap::new()) }
    }

    pub fn credential(&self, key: &Key) -> Result<String> {
        self.credential_at(key, Instant::now())
    }

    fn credential_at(&self, key: &Key, now: Instant) -> Result<String> {
        let Auth::ClientCredentials { token_url, client_id, token_format } = &key.auth else { return Ok(key.secret.clone()) };
        let fingerprint = fingerprint(key);
        if let Some(token) = self.cached(&key.name, &fingerprint, now) {
            return Ok(token);
        }
        let grant = Grant { token_url, client_id, client_secret: &key.secret, format: *token_format };
        let (token, lifetime) = grant.fetch(&self.agent).map_err(|e| {
            let message = format!("getting an access token from {token_url}: {e:#}");
            anyhow!("{}", Redactor::new(&[&key.secret], &key.name).text(&message))
        })?;
        self.store(&key.name, Cached { fingerprint, token: token.clone(), until: now + lifetime }, now);
        Ok(token)
    }

    pub fn current(&self, key: &Key) -> Option<String> {
        let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.get(&key.name).filter(|c| c.fingerprint == fingerprint(key)).map(|c| c.token.clone())
    }

    pub fn forget(&self, key_name: &str) {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).remove(key_name);
    }

    fn cached(&self, name: &str, fingerprint: &[u8], now: Instant) -> Option<String> {
        let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.get(name).filter(|c| c.fingerprint == fingerprint && now < c.until).map(|c| c.token.clone())
    }

    fn store(&self, name: &str, entry: Cached, now: Instant) {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if !cache.contains_key(name) && cache.len() >= MAX_KEYS {
            cache.retain(|_, c| now < c.until);
            if cache.len() >= MAX_KEYS {
                cache.clear();
            }
        }
        cache.insert(name.to_string(), entry);
    }
}

fn fingerprint(key: &Key) -> Vec<u8> {
    let Auth::ClientCredentials { token_url, client_id, token_format } = &key.auth else { return Vec::new() };
    let format = match token_format {
        TokenFormat::Json => "json",
        TokenFormat::Form => "form",
    };
    let mut hasher = Sha256::new();
    for part in [token_url.as_str(), client_id, &key.secret, format] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hasher.finalize().to_vec()
}

struct Grant<'a> {
    token_url: &'a str,
    client_id: &'a str,
    client_secret: &'a str,
    format: TokenFormat,
}

impl Grant<'_> {
    fn body(&self) -> (&'static str, String) {
        match self.format {
            TokenFormat::Json => {
                let body = serde_json::json!({ "grant_type": "client_credentials", "client_id": self.client_id, "client_secret": self.client_secret });
                ("application/json", body.to_string())
            }
            TokenFormat::Form => {
                let encode = |value: &str| percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string();
                let body = format!("grant_type=client_credentials&client_id={}&client_secret={}", encode(self.client_id), encode(self.client_secret));
                ("application/x-www-form-urlencoded", body)
            }
        }
    }

    fn fetch(&self, agent: &ureq::Agent) -> Result<(String, Duration)> {
        let (content_type, body) = self.body();
        let request = ureq::http::Request::builder()
            .method("POST")
            .uri(self.token_url)
            .header("Content-Type", content_type)
            .header("Accept", "application/json")
            .header("Accept-Encoding", "identity")
            .header("User-Agent", "Capsa")
            .body(body.as_bytes())
            .context("building the token request")?;
        let response = agent.run(request).context("the token endpoint could not be reached")?;
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        response.into_body().into_reader().take(MAX_REPLY).read_to_end(&mut bytes).context("reading the token answer")?;
        if !(200..300).contains(&status) {
            let snippet: String = String::from_utf8_lossy(&bytes).chars().take(ERROR_SNIPPET).collect();
            return Err(anyhow!("it answered {status}: {}", snippet.trim()));
        }
        let reply: TokenReply = serde_json::from_slice(&bytes).context("the answer is not JSON with an access_token")?;
        let token = reply.access_token;
        ensure!(!token.is_empty() && token.len() <= MAX_ACCESS_TOKEN, "the access token is empty or longer than {MAX_ACCESS_TOKEN} bytes");
        ensure!(!token.chars().any(char::is_control), "the access token contains a control character");
        let lifetime = reply.expires_in.unwrap_or(DEFAULT_LIFETIME_SECS).saturating_sub(EXPIRY_MARGIN_SECS);
        Ok((token, Duration::from_secs(lifetime)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::vault::Confirm;

    fn key(secret: &str) -> Key {
        Key {
            name: "shop".into(),
            upstream: "https://shop.example.com/api".into(),
            secret: secret.into(),
            header: "Authorization".into(),
            format: "Bearer {}".into(),
            query: None,
            methods: Vec::new(),
            paths: Vec::new(),
            confirm: Confirm::Never,
            auth: Auth::ClientCredentials { token_url: "https://shop.example.com/api/oauth/token".into(), client_id: "SWIA".into(), token_format: TokenFormat::Json },
            created_at: 0,
        }
    }

    #[test]
    fn a_cached_token_is_used_until_it_expires_or_the_key_changes() {
        let tokens = Tokens::new(ureq::Agent::new_with_defaults());
        let now = Instant::now();
        tokens.store("shop", Cached { fingerprint: fingerprint(&key("s1")), token: "t1".into(), until: now + Duration::from_secs(60) }, now);
        assert_eq!(tokens.credential_at(&key("s1"), now).unwrap(), "t1");
        assert_eq!(tokens.current(&key("s1")).as_deref(), Some("t1"));
        assert_eq!(tokens.cached("shop", &fingerprint(&key("s1")), now + Duration::from_secs(61)), None);
        assert_eq!(tokens.cached("shop", &fingerprint(&key("s2")), now), None);
        assert_eq!(tokens.current(&key("s2")), None);
        tokens.forget("shop");
        assert_eq!(tokens.current(&key("s1")), None);
    }

    #[test]
    fn a_static_key_is_its_own_credential() {
        let tokens = Tokens::new(ureq::Agent::new_with_defaults());
        let plain = Key { auth: Auth::Static, ..key("sk-1") };
        assert_eq!(tokens.credential(&plain).unwrap(), "sk-1");
    }

    #[test]
    fn the_cache_holds_at_most_one_entry_per_key() {
        let tokens = Tokens::new(ureq::Agent::new_with_defaults());
        let now = Instant::now();
        for i in 0..=MAX_KEYS {
            tokens.store(&format!("k{i}"), Cached { fingerprint: Vec::new(), token: "t".into(), until: now + Duration::from_secs(60) }, now);
            tokens.store(&format!("k{i}"), Cached { fingerprint: Vec::new(), token: "t".into(), until: now + Duration::from_secs(60) }, now);
        }
        assert!(tokens.cache.lock().unwrap().len() <= MAX_KEYS);
    }

    #[test]
    fn the_form_body_is_encoded() {
        let grant = Grant { token_url: "https://x", client_id: "id 1", client_secret: "s&x", format: TokenFormat::Form };
        assert_eq!(grant.body(), ("application/x-www-form-urlencoded", "grant_type=client_credentials&client_id=id%201&client_secret=s%26x".to_string()));
        let grant = Grant { format: TokenFormat::Json, ..grant };
        let (kind, body) = grant.body();
        assert_eq!(kind, "application/json");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&body).unwrap()["client_secret"], "s&x");
    }
}
