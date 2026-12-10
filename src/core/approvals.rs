use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

pub const WAIT: Duration = Duration::from_secs(120);
pub const MAX_WAITING: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub id: u64,
    pub client: String,
    pub key: String,
    pub method: String,
    pub url: String,
    pub at: i64,
}

#[derive(Default)]
pub struct Approvals {
    waiting: Mutex<Vec<(Ask, Sender<bool>)>>,
    next: AtomicU64,
    revision: AtomicU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Allowed,
    Denied,
    TimedOut,
    Busy,
}

impl Approvals {
    pub fn ask(&self, client: &str, key: &str, method: &str, url: &str, at: i64, wait: Duration) -> Answer {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        {
            let Ok(mut waiting) = self.waiting.lock() else { return Answer::Busy };
            if waiting.len() >= MAX_WAITING {
                return Answer::Busy;
            }
            waiting.push((Ask { id, client: client.into(), key: key.into(), method: method.into(), url: url.into(), at }, tx));
        }
        self.bump();
        let answer = match rx.recv_timeout(wait) {
            Ok(true) => Answer::Allowed,
            Ok(false) => Answer::Denied,
            Err(_) => Answer::TimedOut,
        };
        self.forget(id);
        answer
    }

    pub fn answer(&self, id: u64, allow: bool) {
        let found = self.waiting.lock().ok().and_then(|mut w| w.iter().position(|(a, _)| a.id == id).map(|ix| w.remove(ix)));
        if let Some((_, tx)) = found {
            let _ = tx.send(allow);
        }
        self.bump();
    }

    fn forget(&self, id: u64) {
        if let Ok(mut waiting) = self.waiting.lock() {
            waiting.retain(|(a, _)| a.id != id);
        }
        self.bump();
    }

    pub fn waiting(&self) -> Vec<Ask> {
        self.waiting.lock().map_or_default(|w| w.iter().map(|(a, _)| a.clone()).collect())
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }

    fn bump(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_waiting_request_gets_its_answer() {
        let approvals = Arc::new(Approvals::default());
        let asker = Arc::clone(&approvals);
        let handle = std::thread::spawn(move || asker.ask("c", "k", "POST", "/x", 0, Duration::from_secs(5)));
        let ask = (0..500).find_map(|_| {
            std::thread::sleep(Duration::from_millis(5));
            approvals.waiting().into_iter().next()
        });
        approvals.answer(ask.unwrap().id, true);
        assert_eq!(handle.join().unwrap(), Answer::Allowed);
        assert!(approvals.waiting().is_empty());
    }

    #[test]
    fn a_late_answer_to_a_settled_request_changes_nothing() {
        let approvals = Arc::new(Approvals::default());
        let asker = Arc::clone(&approvals);
        let handle = std::thread::spawn(move || asker.ask("c", "k", "POST", "/x", 0, Duration::from_secs(5)));
        let ask = (0..500).find_map(|_| {
            std::thread::sleep(Duration::from_millis(5));
            approvals.waiting().into_iter().next()
        });
        let id = ask.unwrap().id;
        approvals.answer(id, false);
        approvals.answer(id, true);
        assert_eq!(handle.join().unwrap(), Answer::Denied);
        approvals.answer(id + 1, true);
        assert!(approvals.waiting().is_empty());
    }

    #[test]
    fn no_answer_is_a_no() {
        let approvals = Approvals::default();
        assert_eq!(approvals.ask("c", "k", "POST", "/x", 0, Duration::from_millis(10)), Answer::TimedOut);
        assert!(approvals.waiting().is_empty());
    }
}
