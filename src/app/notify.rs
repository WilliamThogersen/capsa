use crate::core::Hub;
use crate::core::approvals::{Ask, MAX_WAITING, WAIT};
use mac_usernotifications::{Action, Notification, block_on, blocking, check_bundle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const ALLOW: &str = "allow";
const DENY: &str = "deny";
const MAX_OPEN: usize = MAX_WAITING * 2;

pub struct Notifier {
    hub: Arc<Hub>,
    bundled: bool,
    asked: bool,
    allowed: Arc<AtomicBool>,
    open: Arc<AtomicUsize>,
    sent: Vec<u64>,
}

impl Notifier {
    pub fn new(hub: Arc<Hub>) -> Self {
        Self { hub, bundled: check_bundle().is_ok(), asked: false, allowed: Arc::new(AtomicBool::new(false)), open: Arc::new(AtomicUsize::new(0)), sent: Vec::new() }
    }

    pub fn reaches_user(&self, enabled: bool) -> bool {
        enabled && self.bundled && self.allowed.load(Ordering::Relaxed)
    }

    pub fn update(&mut self, waiting: &[Ask], enabled: bool) {
        if enabled && self.bundled && !self.asked {
            self.asked = true;
            self.ask_permission();
        }
        let (fresh, gone) = changes(waiting, &self.sent);
        self.sent = waiting.iter().map(|a| a.id).collect();
        if !self.bundled {
            return;
        }
        for id in gone {
            blocking::close_delivered(&notification_id(id));
        }
        if self.reaches_user(enabled) {
            for ask in fresh {
                self.send(ask);
            }
        }
    }

    fn ask_permission(&self) {
        let allowed = Arc::clone(&self.allowed);
        let _ = std::thread::Builder::new().name("capsa-notify-auth".into()).spawn(move || allowed.store(blocking::request_auth().unwrap_or(false), Ordering::Relaxed));
    }

    fn send(&self, ask: &Ask) {
        if self.open.fetch_add(1, Ordering::Relaxed) >= MAX_OPEN {
            self.open.fetch_sub(1, Ordering::Relaxed);
            return;
        }
        let (hub, open) = (Arc::clone(&self.hub), Arc::clone(&self.open));
        let (id, title, message) = (ask.id, title(ask), message(ask));
        let spawned = std::thread::Builder::new().name("capsa-notify".into()).spawn(move || {
            if let Some(allow) = wait_for_answer(id, title, message) {
                hub.approvals.answer(id, allow);
            }
            open.fetch_sub(1, Ordering::Relaxed);
        });
        if spawned.is_err() {
            self.open.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

fn wait_for_answer(id: u64, title: String, message: String) -> Option<bool> {
    let handle =
        Notification::new().id(&notification_id(id)).title(title).message(message).action(Action::button(ALLOW, "Allow")).action(Action::button(DENY, "Deny")).timeout(WAIT).send_blocking().ok()?;
    let response = block_on(handle.response()).ok()?;
    choice(&response.action_identifier)
}

fn choice(action: &str) -> Option<bool> {
    match action {
        ALLOW => Some(true),
        DENY => Some(false),
        _ => None,
    }
}

fn notification_id(id: u64) -> String {
    format!("capsa.approval.{id}")
}

fn title(ask: &Ask) -> String {
    format!("{} wants to use {}", ask.client, ask.key)
}

fn message(ask: &Ask) -> String {
    format!("{} {}", ask.method, ask.url)
}

fn changes<'a>(waiting: &'a [Ask], sent: &[u64]) -> (Vec<&'a Ask>, Vec<u64>) {
    let fresh = waiting.iter().filter(|a| !sent.contains(&a.id)).collect();
    let gone = sent.iter().copied().filter(|id| !waiting.iter().any(|a| a.id == *id)).collect();
    (fresh, gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(id: u64) -> Ask {
        Ask { id, client: "Claude Code".into(), key: "github".into(), method: "POST".into(), url: "/repos/x/issues".into(), at: 0 }
    }

    #[test]
    fn only_new_approvals_get_a_notification_and_answered_ones_are_withdrawn() {
        let waiting = [ask(1), ask(2), ask(3)];
        let (fresh, gone) = changes(&waiting, &[1, 4]);
        assert_eq!(fresh.iter().map(|a| a.id).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(gone, [4]);
        let (fresh, gone) = changes(&[], &[]);
        assert!(fresh.is_empty() && gone.is_empty());
    }

    #[test]
    fn only_the_two_buttons_answer() {
        assert_eq!(choice(ALLOW), Some(true));
        assert_eq!(choice(DENY), Some(false));
        assert_eq!(choice("com.apple.UNNotificationDefaultActionIdentifier"), None);
        assert_eq!(choice("com.apple.UNNotificationDismissActionIdentifier"), None);
    }

    #[test]
    fn the_notification_names_the_client_key_and_call() {
        assert_eq!(title(&ask(1)), "Claude Code wants to use github");
        assert_eq!(message(&ask(1)), "POST /repos/x/issues");
        assert_eq!(notification_id(7), "capsa.approval.7");
    }

    #[test]
    fn without_a_bundle_nothing_is_sent() {
        let hub = Arc::new(Hub::new(crate::core::vault::Vault::default(), Box::new(crate::core::vault::Memory::default()), crate::core::requests::Requests::open(None), None, 1));
        let mut notifier = Notifier::new(hub);
        notifier.update(&[ask(1)], true);
        assert!(!notifier.reaches_user(true));
        assert_eq!(notifier.sent, [1]);
        assert_eq!(notifier.open.load(Ordering::Relaxed), 0);
    }
}
