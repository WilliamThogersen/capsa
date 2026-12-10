use base64::Engine as _;
use std::io::Read;

const READ_CHUNK: usize = 16 * 1024;
const MAX_SECRETS: usize = 4;

pub struct Redactor {
    needles: Vec<Vec<u8>>,
    replacement: Vec<u8>,
    pending: Vec<u8>,
}

impl Redactor {
    pub fn new(secrets: &[&str], key_name: &str) -> Self {
        let mut needles: Vec<Vec<u8>> = Vec::new();
        for secret in secrets.iter().filter(|s| !s.is_empty()).take(MAX_SECRETS) {
            for encoded in encodings(secret) {
                let bytes = encoded.into_bytes();
                if !bytes.is_empty() && !needles.contains(&bytes) {
                    needles.push(bytes);
                }
            }
        }
        needles.sort_by_key(|n| std::cmp::Reverse(n.len()));
        Self { needles, replacement: format!("[capsa:{key_name}]").into_bytes(), pending: Vec::new() }
    }

    pub fn feed(&mut self, chunk: &[u8]) -> Vec<u8> {
        self.pending.extend_from_slice(chunk);
        self.replace_pending();
        let hold = self.partial_tail();
        let cut = self.pending.len().saturating_sub(hold);
        let rest = self.pending.split_off(cut);
        std::mem::replace(&mut self.pending, rest)
    }

    pub fn finish(&mut self) -> Vec<u8> {
        self.replace_pending();
        std::mem::take(&mut self.pending)
    }

    pub fn text(&mut self, value: &str) -> String {
        let mut out = self.feed(value.as_bytes());
        out.extend(self.finish());
        String::from_utf8_lossy(&out).into_owned()
    }

    fn replace_pending(&mut self) {
        for needle in &self.needles {
            if contains(&self.pending, needle) {
                self.pending = replace_all(&self.pending, needle, &self.replacement);
            }
        }
    }

    fn partial_tail(&self) -> usize {
        let longest = self.needles.iter().map(Vec::len).max().unwrap_or(0);
        let most = longest.saturating_sub(1).min(self.pending.len());
        (1..=most).rev().find(|&k| self.pending.get(self.pending.len() - k..).is_some_and(|tail| self.needles.iter().any(|n| n.starts_with(tail)))).unwrap_or(0)
    }
}

fn encodings(secret: &str) -> [String; 4] {
    [
        secret.to_string(),
        base64::engine::general_purpose::STANDARD.encode(secret),
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(secret),
        percent_encoding::utf8_percent_encode(secret, percent_encoding::NON_ALPHANUMERIC).to_string(),
    ]
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn replace_all(haystack: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(haystack.len());
    let mut at = 0;
    while at < haystack.len() {
        if haystack.get(at..at + needle.len()) == Some(needle) {
            out.extend_from_slice(replacement);
            at += needle.len();
        } else {
            out.extend(haystack.get(at).copied());
            at += 1;
        }
    }
    out
}

pub struct RedactingReader<R: Read> {
    inner: R,
    redactor: Redactor,
    ready: Vec<u8>,
    offset: usize,
    done: bool,
}

impl<R: Read> RedactingReader<R> {
    pub fn new(inner: R, redactor: Redactor) -> Self {
        Self { inner, redactor, ready: Vec::new(), offset: 0, done: false }
    }

    pub fn next_chunk(&mut self) -> std::io::Result<Option<Vec<u8>>> {
        let mut buf = vec![0_u8; READ_CHUNK];
        while !self.done {
            let n = self.inner.read(&mut buf)?;
            let out = if n == 0 {
                self.done = true;
                self.redactor.finish()
            } else {
                self.redactor.feed(buf.get(..n).unwrap_or_default())
            };
            if !out.is_empty() {
                return Ok(Some(out));
            }
        }
        Ok(None)
    }
}

impl<R: Read> Read for RedactingReader<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if self.offset >= self.ready.len() {
            match self.next_chunk()? {
                Some(chunk) => {
                    self.ready = chunk;
                    self.offset = 0;
                }
                None => return Ok(0),
            }
        }
        let available = self.ready.get(self.offset..).unwrap_or_default();
        let n = available.len().min(out.len());
        if let (Some(dst), Some(src)) = (out.get_mut(..n), available.get(..n)) {
            dst.copy_from_slice(src);
        }
        self.offset += n;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "sk-live-abc123XYZ";

    fn all(chunks: &[&[u8]]) -> String {
        let mut r = Redactor::new(&[SECRET], "openai");
        let mut out = Vec::new();
        for c in chunks {
            out.extend(r.feed(c));
        }
        out.extend(r.finish());
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn the_secret_is_replaced_in_every_encoding() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(SECRET);
        let text = format!("raw {SECRET} b64 {b64} url sk%2Dlive%2Dabc123XYZ");
        let out = all(&[text.as_bytes()]);
        assert!(!out.contains(SECRET));
        assert!(!out.contains(&b64));
        assert!(!out.contains("sk%2Dlive"));
        assert_eq!(out.matches("[capsa:openai]").count(), 3);
    }

    #[test]
    fn a_secret_split_across_chunks_is_still_replaced() {
        let out = all(&[b"data: sk-li", b"ve-abc1", b"23XYZ done"]);
        assert_eq!(out, "data: [capsa:openai] done");
    }

    #[test]
    fn text_without_a_partial_secret_is_not_held_back() {
        let mut r = Redactor::new(&[SECRET], "openai");
        assert_eq!(r.feed(b"data: {\"x\":1}\n\n"), b"data: {\"x\":1}\n\n");
        assert_eq!(r.feed(b"tail sk-"), b"tail ");
        assert_eq!(r.finish(), b"sk-");
    }

    #[test]
    fn the_reader_streams_redacted_bytes() {
        let body = format!("{{\"token\":\"{SECRET}\"}}");
        let mut reader = RedactingReader::new(body.as_bytes(), Redactor::new(&[SECRET], "k"));
        let mut out = String::new();
        reader.read_to_string(&mut out).unwrap();
        assert_eq!(out, "{\"token\":\"[capsa:k]\"}");
    }

    #[test]
    fn several_secrets_are_replaced_even_when_split() {
        let mut r = Redactor::new(&[SECRET, "eyJaccess.token", "", "xyz-77"], "shop");
        let mut out = r.feed(b"id xyz-77, token eyJacc");
        assert_eq!(out, b"id [capsa:shop], token ");
        out.extend(r.feed(b"ess.token and sk-live-abc1"));
        out.extend(r.feed(b"23XYZ"));
        out.extend(r.finish());
        assert_eq!(String::from_utf8(out).unwrap(), "id [capsa:shop], token [capsa:shop] and [capsa:shop]");
    }

    #[test]
    fn at_most_four_secrets_are_kept() {
        let mut r = Redactor::new(&["one1", "two2", "three3", "four4", "five5"], "k");
        assert_eq!(r.text("one1 four4 five5"), "[capsa:k] [capsa:k] five5");
    }
}
