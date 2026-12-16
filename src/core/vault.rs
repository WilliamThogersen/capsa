use anyhow::{Context as _, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::fmt::Write as _;
#[cfg(test)]
use std::sync::Mutex;

pub const MAX_KEYS: usize = 200;
pub const MAX_CLIENTS: usize = 100;
pub const TOKEN_PREFIX: &str = "capsa_";
const MAX_NAME: usize = 40;
const MAX_SECRET: usize = 8192;
const MAX_UPSTREAM: usize = 300;
const MAX_HEADER: usize = 64;
const MAX_RULES: usize = 50;
const MAX_CLIENT_ID: usize = 512;
const TOKEN_BYTES: usize = 20;
const KEYCHAIN_SERVICE: &str = "capsa";
const MAX_VAULT_NAME: usize = 30;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confirm {
    #[default]
    Never,
    Writes,
    Always,
}

impl Confirm {
    pub const ALL: [Confirm; 3] = [Confirm::Never, Confirm::Writes, Confirm::Always];

    pub fn applies(self, method: &str) -> bool {
        match self {
            Confirm::Never => false,
            Confirm::Writes => !is_read(method),
            Confirm::Always => true,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Confirm::Never => "Never",
            Confirm::Writes => "Writes",
            Confirm::Always => "Always",
        }
    }
}

pub fn is_read(method: &str) -> bool {
    matches!(method.to_ascii_uppercase().as_str(), "GET" | "HEAD" | "OPTIONS")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenFormat {
    #[default]
    Json,
    Form,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Auth {
    #[default]
    Static,
    ClientCredentials {
        token_url: String,
        client_id: String,
        #[serde(default)]
        token_format: TokenFormat,
    },
}

impl Auth {
    pub fn validate(&self) -> Result<()> {
        let Auth::ClientCredentials { token_url, client_id, .. } = self else { return Ok(()) };
        check_upstream(token_url).context("the token URL is not valid")?;
        ensure!(!client_id.is_empty(), "the client ID is empty");
        ensure!(client_id.len() <= MAX_CLIENT_ID, "the client ID is longer than {MAX_CLIENT_ID} bytes");
        ensure!(!client_id.chars().any(char::is_control), "the client ID contains a line break or control character");
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub name: String,
    pub upstream: String,
    pub secret: String,
    pub header: String,
    pub format: String,
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub confirm: Confirm,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Destination<'a> {
    pub upstream: &'a str,
    pub header: &'a str,
    pub format: &'a str,
    pub query: Option<&'a str>,
    pub token_url: Option<&'a str>,
}

impl Key {
    pub fn destination(&self) -> Destination<'_> {
        let token_url = match &self.auth {
            Auth::Static => None,
            Auth::ClientCredentials { token_url, .. } => Some(token_url.as_str()),
        };
        Destination { upstream: &self.upstream, header: &self.header, format: &self.format, query: self.query.as_deref(), token_url }
    }

    pub fn header_value(&self, credential: &str) -> String {
        self.format.replace("{}", credential)
    }

    pub fn has_rules(&self) -> bool {
        !self.methods.is_empty() || self.confirm != Confirm::Never
    }

    pub fn validate(&self) -> Result<()> {
        check_name(&self.name)?;
        check_upstream(&self.upstream)?;
        ensure!(!self.secret.is_empty(), "the secret is empty");
        ensure!(self.secret.len() <= MAX_SECRET, "the secret is longer than {MAX_SECRET} bytes");
        ensure!(!self.secret.chars().any(char::is_control), "the secret contains a line break or control character");
        if let Some(param) = &self.query {
            ensure!(is_token(param, MAX_HEADER), "the query parameter name must be letters, digits, '-' or '_'");
        } else {
            ensure!(is_token(&self.header, MAX_HEADER), "the header name must be letters, digits or '-'");
            ensure!(self.format.contains("{}"), "the header format must contain {{}} where the secret goes");
            ensure!(!self.format.chars().any(char::is_control), "the header format contains a control character");
        }
        self.auth.validate()?;
        ensure!(self.methods.len() <= MAX_RULES && self.paths.len() <= MAX_RULES, "at most {MAX_RULES} methods and {MAX_RULES} paths");
        ensure!(self.methods.iter().all(|m| is_token(m, 16) && m.chars().all(|c| c.is_ascii_uppercase())), "methods must be upper case, like GET or POST");
        ensure!(self.paths.iter().all(|p| p.starts_with('/') && !p.split('/').any(|s| s == ".." || s == ".")), "paths must start with / and have no . or .. segments");
        Ok(())
    }
}

pub fn check_name(name: &str) -> Result<()> {
    ensure!(!name.is_empty() && name.len() <= MAX_NAME, "a name is 1 to {MAX_NAME} characters");
    ensure!(name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "a name is lower case letters, digits and '-'");
    Ok(())
}

pub fn check_upstream(upstream: &str) -> Result<()> {
    ensure!(upstream.len() <= MAX_UPSTREAM, "the upstream URL is longer than {MAX_UPSTREAM} characters");
    let uri: ureq::http::Uri = upstream.parse().context("the upstream is not a URL")?;
    let host = uri.host().context("the upstream has no host")?;
    let local = matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1");
    match uri.scheme_str() {
        Some("https") => {}
        Some("http") if local => {}
        Some("http") => bail!("the upstream must use https; http is only for 127.0.0.1 and localhost"),
        _ => bail!("the upstream must start with https://"),
    }
    ensure!(uri.query().is_none(), "the upstream cannot have a query");
    ensure!(!upstream.contains('@'), "the upstream cannot hold a user name or password");
    ensure!(!upstream.contains('#'), "the upstream cannot have a fragment");
    Ok(())
}

fn is_token(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub name: String,
    pub token_hash: String,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    #[serde(default)]
    pub keys: Vec<Key>,
    #[serde(default)]
    pub clients: Vec<Client>,
}

impl Vault {
    pub fn key(&self, name: &str) -> Option<&Key> {
        self.keys.iter().find(|k| k.name == name)
    }

    pub fn client_by_token(&self, token: &str) -> Option<&Client> {
        let hash = token_hash(token);
        self.clients.iter().find(|c| c.token_hash == hash)
    }

    pub fn put_key(&mut self, key: Key, replacing: Option<&str>) -> Result<()> {
        key.validate()?;
        let clash = self.keys.iter().any(|k| k.name == key.name && Some(k.name.as_str()) != replacing);
        ensure!(!clash, "there is already a key named {}", key.name);
        let Some(ix) = replacing.and_then(|old| self.keys.iter().position(|k| k.name == old)) else {
            ensure!(self.keys.len() < MAX_KEYS, "at most {MAX_KEYS} keys");
            self.keys.push(key);
            return Ok(());
        };
        let old = self.keys.get(ix).map_or_default(|k| k.name.clone());
        let new = key.name.clone();
        if let Some(slot) = self.keys.get_mut(ix) {
            *slot = key;
        }
        self.rename_in_clients(&old, &new);
        Ok(())
    }

    fn rename_in_clients(&mut self, old: &str, new: &str) {
        for client in &mut self.clients {
            for name in &mut client.keys {
                if name == old {
                    new.clone_into(name);
                }
            }
        }
    }

    pub fn remove_key(&mut self, name: &str) {
        self.keys.retain(|k| k.name != name);
        for client in &mut self.clients {
            client.keys.retain(|k| k != name);
        }
    }

    pub fn add_client(&mut self, name: &str, keys: Vec<String>, now: i64) -> Result<String> {
        let name = name.trim();
        ensure!(!name.is_empty() && name.chars().count() <= MAX_NAME, "a client name is 1 to {MAX_NAME} characters");
        ensure!(!self.clients.iter().any(|c| c.name == name), "there is already a client named {name}");
        ensure!(self.clients.len() < MAX_CLIENTS, "at most {MAX_CLIENTS} clients");
        let token = new_token()?;
        let keys = keys.into_iter().filter(|k| self.key(k).is_some()).collect();
        self.clients.push(Client { name: name.to_string(), token_hash: token_hash(&token), keys, created_at: now });
        Ok(token)
    }

    pub fn set_client_key(&mut self, client: &str, key: &str, allowed: bool) -> Result<()> {
        ensure!(self.key(key).is_some(), "there is no key named {key}");
        let client = self.clients.iter_mut().find(|c| c.name == client).with_context(|| format!("there is no client named {client}"))?;
        client.keys.retain(|k| k != key);
        if allowed {
            client.keys.push(key.to_string());
        }
        Ok(())
    }

    pub fn new_client_token(&mut self, client: &str) -> Result<String> {
        let client = self.clients.iter_mut().find(|c| c.name == client).with_context(|| format!("there is no client named {client}"))?;
        let token = new_token()?;
        client.token_hash = token_hash(&token);
        Ok(token)
    }

    pub fn remove_client(&mut self, name: &str) {
        self.clients.retain(|c| c.name != name);
    }
}

pub fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

fn new_token() -> Result<String> {
    let mut bytes = [0_u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("no random bytes: {e}"))?;
    Ok(format!("{TOKEN_PREFIX}{}", hex(&bytes)))
}

pub fn find_token(value: &str) -> Option<&str> {
    let start = value.find(TOKEN_PREFIX)?;
    let rest = value.get(start..)?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
    rest.get(..end)
}

pub trait Backend: Send + Sync {
    fn load(&self) -> Result<Option<String>>;
    fn save(&self, json: &str) -> Result<()>;
}

pub struct Keychain {
    account: String,
}

pub struct Accounts {
    pub vault: Keychain,
    pub requests: Keychain,
}

impl Keychain {
    pub fn from_env() -> Result<Accounts> {
        let Some(name) = std::env::var_os("CAPSA_VAULT") else {
            return Ok(Accounts { vault: Keychain { account: "vault".into() }, requests: Keychain { account: "requests".into() } });
        };
        let name = name.into_string().map_err(|_| anyhow::anyhow!("CAPSA_VAULT is not valid text"))?;
        check_vault_name(&name)?;
        Ok(Accounts { requests: Keychain { account: format!("{name}-requests") }, vault: Keychain { account: name } })
    }
}

fn check_vault_name(name: &str) -> Result<()> {
    ensure!(!name.is_empty() && name.len() <= MAX_VAULT_NAME, "CAPSA_VAULT is 1 to {MAX_VAULT_NAME} characters");
    ensure!(name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "CAPSA_VAULT is lower case letters, digits and '-'");
    ensure!(name != "vault" && name != "requests" && !name.ends_with("-requests"), "CAPSA_VAULT names a vault other than Capsa's own");
    Ok(())
}

impl Backend for Keychain {
    fn load(&self) -> Result<Option<String>> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, &self.account)?;
        match entry.get_password() {
            Ok(json) => Ok(Some(json)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(anyhow::Error::new(e).context(format!("reading Capsa's {} from the Keychain", self.account))),
        }
    }

    fn save(&self, json: &str) -> Result<()> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, &self.account)?;
        entry.set_password(json).with_context(|| format!("saving Capsa's {} in the Keychain", self.account))
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct Memory(Mutex<Option<String>>);

#[cfg(test)]
impl Memory {
    pub fn with(json: &str) -> Self {
        Self(Mutex::new(Some(json.to_string())))
    }
}

#[cfg(test)]
impl Backend for Memory {
    fn load(&self) -> Result<Option<String>> {
        Ok(self.0.lock().map_err(|_| anyhow::anyhow!("memory vault lock"))?.clone())
    }

    fn save(&self, json: &str) -> Result<()> {
        *self.0.lock().map_err(|_| anyhow::anyhow!("memory vault lock"))? = Some(json.to_string());
        Ok(())
    }
}

pub fn load(backend: &dyn Backend) -> Result<Vault> {
    match backend.load()? {
        Some(json) => serde_json::from_str(&json).context("the Capsa vault in the Keychain could not be read"),
        None => Ok(Vault::default()),
    }
}

pub fn save(backend: &dyn Backend, vault: &Vault) -> Result<()> {
    backend.save(&serde_json::to_string(vault)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vault_name_is_plain_and_not_capsas_own() {
        assert!(check_vault_name("demo").is_ok());
        assert!(check_vault_name("demo-2").is_ok());
        assert!(check_vault_name("").is_err());
        assert!(check_vault_name("Demo").is_err());
        assert!(check_vault_name("a/b").is_err());
        assert!(check_vault_name(&"a".repeat(31)).is_err());
        assert!(check_vault_name("vault").is_err());
        assert!(check_vault_name("requests").is_err());
        assert!(check_vault_name("demo-requests").is_err());
    }

    pub fn key(name: &str) -> Key {
        Key {
            name: name.into(),
            upstream: "https://api.example.com".into(),
            secret: "sk-test-123456".into(),
            header: "Authorization".into(),
            format: "Bearer {}".into(),
            query: None,
            methods: Vec::new(),
            paths: Vec::new(),
            confirm: Confirm::Never,
            auth: Auth::Static,
            created_at: 0,
        }
    }

    fn shopware(name: &str) -> Key {
        Key {
            upstream: "https://shop.example.com/api".into(),
            auth: Auth::ClientCredentials { token_url: "https://shop.example.com/api/oauth/token".into(), client_id: "SWIA123".into(), token_format: TokenFormat::Json },
            ..key(name)
        }
    }

    #[test]
    fn a_client_credentials_key_checks_its_token_url_and_client_id() {
        assert!(shopware("s").validate().is_ok());
        let with = |token_url: &str, client_id: &str| Key { auth: Auth::ClientCredentials { token_url: token_url.into(), client_id: client_id.into(), token_format: TokenFormat::Form }, ..key("s") };
        assert!(with("http://127.0.0.1:9000/token", "id").validate().is_ok());
        assert!(with("http://shop.example.com/api/oauth/token", "id").validate().is_err());
        assert!(with("https://shop.example.com/token?x=1", "id").validate().is_err());
        assert!(with("https://shop.example.com/token", "").validate().is_err());
        assert!(with("https://shop.example.com/token", "a\nb").validate().is_err());
        assert!(with("https://shop.example.com/token", &"x".repeat(MAX_CLIENT_ID + 1)).validate().is_err());
    }

    #[test]
    fn a_vault_without_auth_still_loads_and_client_credentials_round_trip() {
        let old = r#"{"keys":[{"name":"gh","upstream":"https://api.github.com","secret":"s","header":"Authorization","format":"Bearer {}"}],"clients":[]}"#;
        let memory = Memory::default();
        memory.save(old).unwrap();
        assert_eq!(load(&memory).unwrap().keys[0].auth, Auth::Static);
        let mut v = Vault::default();
        v.put_key(shopware("shop"), None).unwrap();
        save(&memory, &v).unwrap();
        let json = memory.load().unwrap().unwrap();
        assert!(json.contains(r#""auth":{"kind":"clientCredentials","tokenUrl":"https://shop.example.com/api/oauth/token","clientId":"SWIA123","tokenFormat":"json"}"#), "{json}");
        assert_eq!(load(&memory).unwrap(), v);
    }

    #[test]
    fn a_key_needs_https_unless_it_is_local() {
        assert!(key("a").validate().is_ok());
        let mut k = key("a");
        k.upstream = "http://api.example.com".into();
        assert!(k.validate().is_err());
        k.upstream = "http://127.0.0.1:8080".into();
        assert!(k.validate().is_ok());
        k.upstream = "https://user:pw@api.example.com".into();
        assert!(k.validate().is_err());
        k.upstream = "https://api.example.com/v1?x=1".into();
        assert!(k.validate().is_err());
    }

    #[test]
    fn a_key_name_is_a_path_segment() {
        assert!(check_name("github-2").is_ok());
        assert!(check_name("GitHub").is_err());
        assert!(check_name("_capsa").is_err());
        assert!(check_name("a/b").is_err());
        assert!(check_name("").is_err());
    }

    #[test]
    fn rules_are_checked() {
        let mut k = key("a");
        k.methods = vec!["get".into()];
        assert!(k.validate().is_err());
        k.methods = vec!["GET".into()];
        k.paths = vec!["/repos/../admin".into()];
        assert!(k.validate().is_err());
        k.paths = vec!["/repos/acme".into()];
        assert!(k.validate().is_ok());
        k.secret = "a\nb".into();
        assert!(k.validate().is_err());
    }

    #[test]
    fn a_client_is_found_by_its_token_only() {
        let mut v = Vault::default();
        v.put_key(key("github"), None).unwrap();
        let token = v.add_client("Claude Code", vec!["github".into(), "missing".into()], 0).unwrap();
        assert!(token.starts_with(TOKEN_PREFIX));
        let client = v.client_by_token(&token).unwrap();
        assert_eq!(client.keys, vec!["github".to_string()]);
        assert!(!client.token_hash.contains(&token));
        assert!(v.client_by_token("capsa_00").is_none());
        let fresh = v.new_client_token("Claude Code").unwrap();
        assert!(v.client_by_token(&token).is_none());
        assert!(v.client_by_token(&fresh).is_some());
    }

    #[test]
    fn renaming_and_removing_a_key_follow_into_clients() {
        let mut v = Vault::default();
        v.put_key(key("gh"), None).unwrap();
        v.add_client("c", vec!["gh".into()], 0).unwrap();
        v.put_key(key("github"), Some("gh")).unwrap();
        assert_eq!(v.clients[0].keys, vec!["github".to_string()]);
        assert!(v.put_key(key("github"), None).is_err());
        v.remove_key("github");
        assert!(v.clients[0].keys.is_empty());
    }

    #[test]
    fn a_token_is_found_inside_a_header_value() {
        assert_eq!(find_token("Bearer capsa_ab12"), Some("capsa_ab12"));
        assert_eq!(find_token("capsa_ab12"), Some("capsa_ab12"));
        assert_eq!(find_token("Bearer sk-123"), None);
    }

    #[test]
    fn the_vault_round_trips_through_a_backend() {
        let memory = Memory::default();
        assert_eq!(load(&memory).unwrap(), Vault::default());
        let mut v = Vault::default();
        v.put_key(key("a"), None).unwrap();
        save(&memory, &v).unwrap();
        assert_eq!(load(&memory).unwrap(), v);
    }

    #[test]
    fn writes_are_everything_but_reads() {
        assert!(!Confirm::Writes.applies("GET"));
        assert!(!Confirm::Writes.applies("options"));
        assert!(Confirm::Writes.applies("POST"));
        assert!(Confirm::Writes.applies("PROPFIND"));
        assert!(Confirm::Always.applies("GET"));
        assert!(!Confirm::Never.applies("DELETE"));
    }
}
