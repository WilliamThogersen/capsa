use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub const KEPT_IN_MEMORY: usize = 500;
const ROTATE_AT: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Sent,
    Denied,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub at: i64,
    pub client: String,
    pub key: String,
    pub method: String,
    pub path: String,
    pub status: Option<u16>,
    pub outcome: Outcome,
    pub ms: u64,
    pub note: String,
}

pub struct Activity {
    recent: Mutex<VecDeque<Entry>>,
    file: Option<PathBuf>,
    revision: AtomicU64,
}

impl Activity {
    pub fn open(file: Option<PathBuf>) -> Self {
        let recent = file.as_ref().map_or_default(read_tail);
        Self { recent: Mutex::new(recent), file, revision: AtomicU64::new(0) }
    }

    pub fn push(&self, entry: Entry) {
        if let Some(file) = &self.file {
            append(file, &entry);
        }
        if let Ok(mut recent) = self.recent.lock() {
            recent.push_front(entry);
            recent.truncate(KEPT_IN_MEMORY);
        }
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    pub fn recent(&self) -> Vec<Entry> {
        self.recent.lock().map_or_default(|r| r.iter().cloned().collect())
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }
}

fn append(file: &PathBuf, entry: &Entry) {
    if std::fs::metadata(file).is_ok_and(|m| m.len() > ROTATE_AT) {
        let _ = std::fs::rename(file, file.with_extension("1.jsonl"));
    }
    let Ok(line) = serde_json::to_string(entry) else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = writeln!(f, "{line}");
    }
}

fn read_tail(file: &PathBuf) -> VecDeque<Entry> {
    let Ok(meta) = std::fs::metadata(file) else { return VecDeque::new() };
    if meta.len() > ROTATE_AT * 2 {
        return VecDeque::new();
    }
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut entries: VecDeque<Entry> = text.lines().rev().filter_map(|l| serde_json::from_str(l).ok()).take(KEPT_IN_MEMORY).collect();
    entries.shrink_to_fit();
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: i64) -> Entry {
        Entry { at: n, client: "c".into(), key: "k".into(), method: "GET".into(), path: "/".into(), status: Some(200), outcome: Outcome::Sent, ms: 1, note: String::new() }
    }

    #[test]
    fn newest_first_and_kept_on_disk() {
        let dir = std::env::temp_dir().join(format!("capsa-activity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("activity.jsonl");
        let activity = Activity::open(Some(file.clone()));
        activity.push(entry(1));
        activity.push(entry(2));
        assert_eq!(activity.recent().first().unwrap().at, 2);
        assert_eq!(activity.revision(), 2);
        let again = Activity::open(Some(file));
        assert_eq!(again.recent().iter().map(|e| e.at).collect::<Vec<_>>(), vec![2, 1]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
