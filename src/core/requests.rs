use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub const MAX_REQUESTS: usize = 50;
const MAX_WHY: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyRequest {
    pub name: String,
    pub upstream: String,
    pub why: String,
    pub at: i64,
}

#[derive(Debug, Deserialize)]
pub struct Incoming {
    pub name: String,
    pub upstream: String,
    #[serde(default)]
    pub why: String,
}

pub struct Requests {
    list: Mutex<Vec<KeyRequest>>,
    file: Option<PathBuf>,
    revision: AtomicU64,
}

impl Requests {
    pub fn open(file: Option<PathBuf>) -> Self {
        let list = file.as_ref().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Vec<KeyRequest>>(&b).ok()).unwrap_or_default();
        Self { list: Mutex::new(list.into_iter().take(MAX_REQUESTS).collect()), file, revision: AtomicU64::new(0) }
    }

    pub fn add(&self, incoming: Incoming, at: i64) -> Result<()> {
        crate::core::vault::check_name(&incoming.name)?;
        crate::core::vault::check_upstream(&incoming.upstream)?;
        let why: String = incoming.why.chars().filter(|c| !c.is_control()).take(MAX_WHY).collect();
        let mut list = self.list.lock().map_err(|_| anyhow::anyhow!("requests lock"))?;
        list.retain(|r| r.name != incoming.name);
        ensure!(list.len() < MAX_REQUESTS, "there are already {MAX_REQUESTS} key requests waiting");
        list.insert(0, KeyRequest { name: incoming.name, upstream: incoming.upstream, why, at });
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
        if let (Some(file), Ok(json)) = (&self.file, serde_json::to_vec_pretty(list)) {
            let _ = std::fs::write(file, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incoming(name: &str, why: &str) -> Incoming {
        Incoming { name: name.into(), upstream: "https://api.github.com".into(), why: why.into() }
    }

    #[test]
    fn a_request_replaces_an_older_one_for_the_same_name() {
        let requests = Requests::open(None);
        requests.add(incoming("github", "one"), 1).unwrap();
        requests.add(incoming("github", "two\u{1b}[2J"), 2).unwrap();
        let list = requests.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].why, "two[2J");
        requests.dismiss("github");
        assert!(requests.list().is_empty());
    }

    #[test]
    fn a_request_must_name_a_valid_key_and_upstream() {
        let requests = Requests::open(None);
        assert!(requests.add(incoming("Bad Name", ""), 0).is_err());
        assert!(requests.add(Incoming { name: "x".into(), upstream: "http://evil.com".into(), why: String::new() }, 0).is_err());
    }
}
