use crate::core::activity::{PREVIEW_BYTES, preview};
use crate::core::redact::Redactor;
use crate::core::vault::{Key, TOKEN_PREFIX};

const HIDDEN_TOKEN: &str = "[capsa:token]";

#[derive(Default)]
pub struct Capture {
    head: Vec<u8>,
    total: usize,
}

impl Capture {
    pub fn add(&mut self, chunk: &[u8]) {
        let room = PREVIEW_BYTES.saturating_sub(self.head.len());
        self.head.extend_from_slice(chunk.get(..room).unwrap_or(chunk));
        self.total = self.total.saturating_add(chunk.len());
    }

    pub fn text(&self) -> String {
        hide_tokens(&preview(&self.head, self.total > self.head.len(), self.total))
    }
}

pub fn body(key: Option<&Key>, body: &[u8]) -> String {
    let head = body.get(..PREVIEW_BYTES * 2).unwrap_or(body);
    let more = head.len() < body.len();
    let shown = match key {
        Some(key) => {
            let mut redactor = Redactor::new(&key.secret, &key.name);
            let mut out = redactor.feed(head);
            if !more {
                out.extend(redactor.finish());
            }
            out
        }
        None => head.to_vec(),
    };
    hide_tokens(&preview(&shown, more, body.len()))
}

pub fn text(key: Option<&Key>, value: &str) -> String {
    let redacted = key.map_or_else(|| value.to_string(), |key| Redactor::new(&key.secret, &key.name).text(value));
    hide_tokens(&preview(redacted.as_bytes(), false, redacted.len()))
}

pub fn hide_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(TOKEN_PREFIX) {
        out.push_str(before);
        out.push_str(HIDDEN_TOKEN);
        rest = after.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_hidden() {
        assert_eq!(hide_tokens("a=capsa_ab12&b=1"), "a=[capsa:token]&b=1");
        assert_eq!(hide_tokens("no token"), "no token");
    }

    #[test]
    fn a_capture_keeps_only_the_head() {
        let mut capture = Capture::default();
        capture.add(&[b'x'; 1500]);
        capture.add(&[b'y'; 1500]);
        let text = capture.text();
        assert_eq!(text.len(), PREVIEW_BYTES + 3);
        assert!(text.ends_with("y..."));
    }
}
