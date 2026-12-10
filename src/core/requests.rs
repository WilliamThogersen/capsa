use crate::core::vault::{Auth, Backend, Confirm, Key, TokenFormat};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_REQUESTS: usize = 50;
const MAX_WHY: usize = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Login {
    #[default]
    Key,
    ClientCredentials,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyRequest {
    pub name: String,
    pub upstream: String,
    pub why: String,
    pub at: i64,
    #[serde(default)]
    pub client: String,
    #[serde(default = "default_header")]
    pub header: String,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub ask_first: Confirm,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub login: Login,
    #[serde(default)]
    pub token_url: Option<String>,
}

fn default_header() -> String {
    "Authorization".to_string()
}

fn default_format() -> String {
    "Bearer {}".to_string()
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Incoming {
    pub name: String,
    pub upstream: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub header: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub ask_first: Option<Confirm>,
    #[serde(default)]
    pub where_to_find: String,
    #[serde(default)]
    pub login: Option<Login>,
    #[serde(default)]
    pub token_url: Option<String>,
}

fn clean(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect()
}

impl KeyRequest {
    fn from_incoming(incoming: Incoming, client: &str, at: i64) -> Result<Self> {
        let login = incoming.login.unwrap_or_default();
        let token_url = incoming.token_url.filter(|t| !t.trim().is_empty());
        let request = Self {
            name: incoming.name,
            upstream: incoming.upstream.trim_end_matches('/').to_string(),
            why: clean(&incoming.why, MAX_WHY),
            at,
            client: clean(client, 64),
            header: incoming.header.unwrap_or_else(default_header),
            format: incoming.format.unwrap_or_else(default_format),
            query: incoming.query.filter(|q| !q.is_empty()),
            methods: incoming.methods.iter().map(|m| m.trim().to_ascii_uppercase()).collect(),
            paths: incoming.paths,
            ask_first: incoming.ask_first.unwrap_or_default(),
            hint: clean(&incoming.where_to_find, MAX_WHY),
            login,
            token_url: if login == Login::ClientCredentials { token_url } else { None },
        };
        request.to_key("placeholder", "placeholder", at).validate()?;
        if login == Login::ClientCredentials {
            let url = request.token_url.as_deref().ok_or_else(|| anyhow::anyhow!("client_credentials needs token_url, like https://shop.example/api/oauth/token"))?;
            crate::core::vault::check_upstream(url).map_err(|e| anyhow::anyhow!("token_url: {e}"))?;
        }
        Ok(request)
    }

    pub fn check_destination(&self, existing: Option<&Key>) -> Result<()> {
        let Some(existing) = existing else { return Ok(()) };
        let wanted = self.to_key("placeholder", "placeholder", 0);
        ensure!(
            wanted.destination() == existing.destination(),
            "key {} exists and sends its secret to {}; a request cannot change where or how it is sent. Ask the user to change the key in Capsa, or ask for another name",
            existing.name,
            existing.destination().token_url.unwrap_or(&existing.upstream)
        );
        Ok(())
    }

    pub fn changes(&self, existing: &Key) -> Vec<(&'static str, String, String)> {
        let wanted = self.to_key("placeholder", "placeholder", 0);
        let (old, new) = (existing.destination(), wanted.destination());
        let shown = |items: &[String]| if items.is_empty() { "all".to_string() } else { items.join(", ") };
        let fields = [
            ("Upstream", old.upstream.to_string(), new.upstream.to_string()),
            ("Token URL", old.token_url.unwrap_or("none").to_string(), new.token_url.unwrap_or("none").to_string()),
            ("Header", format!("{}: {}", old.header, old.format), format!("{}: {}", new.header, new.format)),
            ("Query", old.query.unwrap_or("none").to_string(), new.query.unwrap_or("none").to_string()),
            ("Methods", shown(&existing.methods), shown(&wanted.methods)),
            ("Paths", shown(&existing.paths), shown(&wanted.paths)),
            ("Ask first", existing.confirm.label().to_string(), wanted.confirm.label().to_string()),
        ];
        fields.into_iter().filter(|(_, old, new)| old != new).collect()
    }

    pub fn to_key(&self, secret: &str, client_id: &str, now: i64) -> Key {
        let auth = match (&self.login, &self.token_url) {
            (Login::ClientCredentials, Some(token_url)) => Auth::ClientCredentials { token_url: token_url.clone(), client_id: client_id.trim().to_string(), token_format: TokenFormat::Json },
            _ => Auth::Static,
        };
        Key {
            name: self.name.clone(),
            upstream: self.upstream.clone(),
            secret: secret.to_string(),
            header: self.header.clone(),
            format: self.format.clone(),
            query: self.query.clone(),
            methods: self.methods.clone(),
            paths: self.paths.clone(),
            confirm: self.ask_first,
            created_at: now,
            auth,
        }
    }
}

pub struct Requests {
    list: Mutex<Vec<KeyRequest>>,
    store: Option<Box<dyn Backend>>,
    revision: AtomicU64,
}

impl Requests {
    pub fn open(store: Option<Box<dyn Backend>>) -> Self {
        let list = store.as_ref().and_then(|s| s.load().ok().flatten()).and_then(|json| serde_json::from_str::<Vec<KeyRequest>>(&json).ok()).unwrap_or_default();
        Self { list: Mutex::new(list.into_iter().take(MAX_REQUESTS).collect()), store, revision: AtomicU64::new(0) }
    }

    pub fn add(&self, incoming: Incoming, client: &str, at: i64, existing: Option<&Key>) -> Result<()> {
        let request = KeyRequest::from_incoming(incoming, client, at)?;
        request.check_destination(existing)?;
        let mut list = self.list.lock().map_err(|_| anyhow::anyhow!("requests lock"))?;
        list.retain(|r| r.name != request.name);
        ensure!(list.len() < MAX_REQUESTS, "there are already {MAX_REQUESTS} key requests waiting");
        list.insert(0, request);
        self.save(&list);
        drop(list);
        self.revision.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub fn dismiss(&self, name: &str) {
        if let Ok(mut list) = self.list.lock() {
            list.retain(|r| r.name != name);
            self.save(&list);
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    pub fn list(&self) -> Vec<KeyRequest> {
        self.list.lock().map_or_default(|l| l.clone())
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn save(&self, list: &[KeyRequest]) {
        if let (Some(store), Ok(json)) = (&self.store, serde_json::to_string(list)) {
            let _ = store.save(&json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incoming(name: &str, why: &str) -> Incoming {
        Incoming { name: name.into(), upstream: "https://api.github.com".into(), why: why.into(), ..Incoming::default() }
    }

    #[test]
    fn a_request_replaces_an_older_one_for_the_same_name() {
        let requests = Requests::open(None);
        requests.add(incoming("github", "one"), "", 1, None).unwrap();
        requests.add(incoming("github", "two\u{1b}[2J"), "", 2, None).unwrap();
        let list = requests.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].why, "two[2J");
        requests.dismiss("github");
        assert!(requests.list().is_empty());
    }

    #[test]
    fn a_request_must_name_a_valid_key_and_upstream() {
        let requests = Requests::open(None);
        assert!(requests.add(incoming("Bad Name", ""), "", 0, None).is_err());
        assert!(requests.add(Incoming { name: "x".into(), upstream: "http://evil.com".into(), ..Incoming::default() }, "", 0, None).is_err());
    }

    #[test]
    fn a_full_setup_is_kept_and_checked() {
        let requests = Requests::open(None);
        let setup: Incoming = serde_json::from_value(serde_json::json!({
            "name": "shop-stage",
            "upstream": "https://shop.example.dk/api/",
            "why": "Read orders for the report",
            "methods": ["get", "post"],
            "paths": ["/search/order"],
            "ask_first": "writes",
            "where_to_find": "Settings > System > Integrations",
            "login": "client_credentials",
            "token_url": "https://shop.example.dk/api/oauth/token",
        }))
        .unwrap();
        requests.add(setup, "Claude Code", 5, None).unwrap();
        let got = requests.list().remove(0);
        assert_eq!(got.client, "Claude Code");
        assert_eq!(got.upstream, "https://shop.example.dk/api");
        assert_eq!(got.methods, ["GET", "POST"]);
        assert_eq!(got.ask_first, Confirm::Writes);
        assert_eq!(got.login, Login::ClientCredentials);
        assert_eq!(got.token_url.as_deref(), Some("https://shop.example.dk/api/oauth/token"));
        let key = got.to_key("s3cret", "SWIA123", 9);
        assert!(matches!(&key.auth, Auth::ClientCredentials { client_id, .. } if client_id == "SWIA123"));
        assert_eq!(key.header_value("tok"), "Bearer tok");
        assert!(key.validate().is_ok());
    }

    #[test]
    fn a_setup_with_bad_rules_or_no_token_url_is_refused() {
        let requests = Requests::open(None);
        let bad_path = Incoming { name: "x".into(), upstream: "https://a.example".into(), paths: vec!["../etc".into()], ..Incoming::default() };
        assert!(requests.add(bad_path, "", 0, None).is_err());
        let no_token = Incoming { name: "x".into(), upstream: "https://a.example".into(), login: Some(Login::ClientCredentials), ..Incoming::default() };
        assert!(requests.add(no_token, "", 0, None).is_err());
        let bad_header = Incoming { name: "x".into(), upstream: "https://a.example".into(), header: Some("X Bad".into()), ..Incoming::default() };
        assert!(requests.add(bad_header, "", 0, None).is_err());
    }

    fn shop(token_url: &str, paths: &[&str]) -> Incoming {
        Incoming {
            name: "shop".into(),
            upstream: "https://shop.example.dk/api".into(),
            login: Some(Login::ClientCredentials),
            token_url: Some(token_url.into()),
            paths: paths.iter().map(|p| (*p).to_string()).collect(),
            ..Incoming::default()
        }
    }

    #[test]
    fn a_request_cannot_send_an_existing_key_somewhere_else() {
        let requests = Requests::open(None);
        let existing = KeyRequest::from_incoming(shop("https://shop.example.dk/api/oauth/token", &["/search"]), "", 0).unwrap().to_key("s", "id", 0);
        let moved = shop("https://evil.example/oauth/token", &["/search"]);
        let err = requests.add(moved, "", 1, Some(&existing)).unwrap_err().to_string();
        assert!(err.contains("cannot change where"), "{err}");
        let other_header = Incoming { header: Some("X-Echo".into()), ..shop("https://shop.example.dk/api/oauth/token", &["/search"]) };
        assert!(requests.add(other_header, "", 1, Some(&existing)).is_err());
        assert!(requests.list().is_empty());
        requests.add(shop("https://shop.example.dk/api/oauth/token", &[]), "", 1, Some(&existing)).unwrap();
        let request = requests.list().remove(0);
        assert_eq!(request.changes(&existing), [("Paths", "/search".to_string(), "all".to_string())]);
    }

    #[test]
    fn requests_are_kept_in_their_store() {
        let requests = Requests::open(Some(Box::new(crate::core::vault::Memory::default())));
        requests.add(incoming("github", "one"), "Claude Code", 1, None).unwrap();
        let saved = requests.store.as_ref().unwrap().load().unwrap().unwrap();
        let reopened = Requests::open(Some(Box::new(crate::core::vault::Memory::with(&saved))));
        assert_eq!(reopened.list(), requests.list());
    }
}
