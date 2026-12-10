pub mod activity;
pub mod approvals;
pub mod policy;
pub mod presets;
pub mod redact;
pub mod requests;
pub mod vault;

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};

pub const DEFAULT_PORT: u16 = 7878;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub appearance: Appearance,
    #[serde(default = "default_notifications")]
    pub notifications: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    System,
    #[default]
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

fn default_notifications() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self { port: DEFAULT_PORT, appearance: Appearance::default(), notifications: true }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        let file = dir.join("settings.json");
        let tmp = dir.join("settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, &file).with_context(|| format!("saving {}", file.display()))
    }
}

pub fn app_dir() -> Result<PathBuf> {
    let dir = match std::env::var_os("CAPSA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => dirs::data_dir().context("no Application Support folder")?.join("Capsa"),
    };
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    Ok(dir)
}

pub fn now_ms() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

pub struct Hub {
    vault: RwLock<vault::Vault>,
    backend: Box<dyn vault::Backend>,
    pub activity: activity::Activity,
    pub approvals: approvals::Approvals,
    pub requests: requests::Requests,
    pub port: u16,
    revision: AtomicU64,
}

impl Hub {
    pub fn open(dir: &Path, backend: Box<dyn vault::Backend>, requests: Box<dyn vault::Backend>, port: u16) -> Result<Self> {
        let loaded = vault::load(backend.as_ref())?;
        Ok(Self::new(loaded, backend, requests::Requests::open(Some(requests)), Some(dir), port))
    }

    pub fn new(loaded: vault::Vault, backend: Box<dyn vault::Backend>, requests: requests::Requests, dir: Option<&Path>, port: u16) -> Self {
        Self {
            vault: RwLock::new(loaded),
            backend,
            activity: activity::Activity::open(dir.map(|d| d.join("activity.jsonl"))),
            approvals: approvals::Approvals::default(),
            requests,
            port,
            revision: AtomicU64::new(0),
        }
    }

    pub fn vault(&self) -> RwLockReadGuard<'_, vault::Vault> {
        self.vault.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn change<T>(&self, edit: impl FnOnce(&mut vault::Vault) -> Result<T>) -> Result<T> {
        let mut guard = self.vault.write().unwrap_or_else(PoisonError::into_inner);
        let mut next = guard.clone();
        let out = edit(&mut next)?;
        vault::save(self.backend.as_ref(), &next)?;
        *guard = next;
        drop(guard);
        self.revision.fetch_add(1, Ordering::Relaxed);
        Ok(out)
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed).wrapping_add(self.activity.revision()).wrapping_add(self.approvals.revision()).wrapping_add(self.requests.revision())
    }

    pub fn add_request(&self, incoming: requests::Incoming, client: &str, at: i64) -> Result<()> {
        let existing = self.vault().key(&incoming.name).cloned();
        self.requests.add(incoming, client, at, existing.as_ref())
    }

    pub fn base_url(&self, key: &str) -> String {
        format!("http://127.0.0.1:{}/{key}", self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_default_to_light() {
        let dir = std::env::temp_dir().join(format!("capsa-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Settings::load(&dir).appearance, Appearance::Light);
        let settings = Settings { port: 9000, appearance: Appearance::Dark, notifications: false };
        settings.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), settings);
        std::fs::write(dir.join("settings.json"), "{\"port\": 8000}").unwrap();
        assert_eq!(Settings::load(&dir), Settings { port: 8000, appearance: Appearance::Light, notifications: true });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_change_leaves_the_vault_alone() {
        let hub = Hub::new(vault::Vault::default(), Box::new(vault::Memory::default()), requests::Requests::open(None), None, 1);
        let before = hub.revision();
        assert!(hub.change(|v| v.add_client("", Vec::new(), 0)).is_err());
        assert!(hub.vault().clients.is_empty());
        assert_eq!(hub.revision(), before);
        hub.change(|v| v.add_client("c", Vec::new(), 0)).unwrap();
        assert_eq!(hub.vault().clients.len(), 1);
        assert_ne!(hub.revision(), before);
    }
}
