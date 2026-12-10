use anyhow::{Context as _, Result, bail, ensure};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};

pub const MAX_HEAD: usize = 64 * 1024;
pub const MAX_BODY: usize = 32 * 1024 * 1024;
const MAX_HEADERS: usize = 100;
const MAX_CHUNK_LINE: u64 = 1024;
const READ_CHUNK: usize = 8192;

pub struct Incoming {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Incoming {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

pub fn read_request(stream: &mut impl Read) -> Result<Incoming> {
    let mut buf = Vec::with_capacity(READ_CHUNK);
    let mut chunk = [0_u8; READ_CHUNK];
    let head_len = loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
        ensure!(buf.len() < MAX_HEAD, "the request head is larger than {MAX_HEAD} bytes");
        let n = stream.read(&mut chunk)?;
        ensure!(n > 0, "the connection closed before the request was complete");
        buf.extend_from_slice(chunk.get(..n).unwrap_or_default());
    };
    let (method, target, headers) = parse_head(buf.get(..head_len).unwrap_or_default())?;
    let rest = buf.get(head_len..).unwrap_or_default().to_vec();
    let mut reader = BufReader::new(std::io::Cursor::new(rest).chain(stream));
    let chunked = headers.iter().any(|(n, v)| n.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked"));
    let length = headers.iter().find(|(n, _)| n.eq_ignore_ascii_case("content-length")).map(|(_, v)| v.trim().parse::<usize>()).transpose().context("a bad Content-Length")?;
    let body = if chunked { read_chunked(&mut reader)? } else { read_exact_body(&mut reader, length.unwrap_or(0))? };
    Ok(Incoming { method, target, headers, body })
}

type Head = (String, String, Vec<(String, String)>);

fn parse_head(head: &[u8]) -> Result<Head> {
    let mut slots = [httparse::EMPTY_HEADER; MAX_HEADERS];
    let mut request = httparse::Request::new(&mut slots);
    match request.parse(head).context("a malformed request")? {
        httparse::Status::Complete(_) => {}
        httparse::Status::Partial => bail!("an incomplete request head"),
    }
    let method = request.method.context("no method")?.to_string();
    let target = request.path.context("no path")?.to_string();
    let headers = request.headers.iter().map(|h| (h.name.to_string(), String::from_utf8_lossy(h.value).into_owned())).collect();
    Ok((method, target, headers))
}

fn read_exact_body(reader: &mut impl Read, length: usize) -> Result<Vec<u8>> {
    ensure!(length <= MAX_BODY, "the request body is larger than {MAX_BODY} bytes");
    let mut body = vec![0_u8; length];
    reader.read_exact(&mut body).context("the request body ended early")?;
    Ok(body)
}

fn read_chunked(reader: &mut impl BufRead) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line = read_line(reader)?;
        let size_text = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16).context("a bad chunk size")?;
        if size == 0 {
            while !read_line(reader)?.is_empty() {}
            return Ok(body);
        }
        ensure!(body.len().saturating_add(size) <= MAX_BODY, "the request body is larger than {MAX_BODY} bytes");
        let start = body.len();
        body.resize(start + size, 0);
        reader.read_exact(body.get_mut(start..).unwrap_or_default())?;
        ensure!(read_line(reader)?.is_empty(), "a chunk did not end with CRLF");
    }
}

fn read_line(reader: &mut impl BufRead) -> Result<String> {
    let mut line = String::new();
    let n = reader.take(MAX_CHUNK_LINE).read_line(&mut line)?;
    ensure!(n > 0 && line.ends_with('\n'), "the request body ended early");
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

pub fn reason(status: u16) -> &'static str {
    ureq::http::StatusCode::from_u16(status).ok().and_then(|s| s.canonical_reason()).unwrap_or("Status")
}

pub fn write_head(w: &mut impl Write, status: u16, headers: &[(String, String)]) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (name, value) in headers {
        if !value.contains(['\r', '\n']) {
            let _ = write!(head, "{name}: {value}\r\n");
        }
    }
    head.push_str("Connection: close\r\n\r\n");
    w.write_all(head.as_bytes())
}

pub fn write_chunk(w: &mut impl Write, data: &[u8]) -> std::io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    w.write_all(format!("{:x}\r\n", data.len()).as_bytes())?;
    w.write_all(data)?;
    w.write_all(b"\r\n")?;
    w.flush()
}

pub fn write_last_chunk(w: &mut impl Write) -> std::io::Result<()> {
    w.write_all(b"0\r\n\r\n")?;
    w.flush()
}

pub fn write_json(w: &mut impl Write, status: u16, value: &serde_json::Value) -> std::io::Result<()> {
    let body = serde_json::to_vec_pretty(value).unwrap_or_default();
    let headers = [("Content-Type".to_string(), "application/json".to_string()), ("Content-Length".to_string(), body.len().to_string())];
    write_head(w, status, &headers)?;
    w.write_all(&body)?;
    w.flush()
}

pub fn write_error(w: &mut impl Write, status: u16, message: &str) -> std::io::Result<()> {
    write_json(w, status, &serde_json::json!({ "error": format!("capsa: {message}") }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &str) -> Result<Incoming> {
        read_request(&mut raw.as_bytes())
    }

    #[test]
    fn a_request_with_a_length_is_read() {
        let req = parse("POST /gh/user?x=1 HTTP/1.1\r\nHost: 127.0.0.1:7878\r\nContent-Length: 5\r\n\r\nhello").unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.target, "/gh/user?x=1");
        assert_eq!(req.header("host"), Some("127.0.0.1:7878"));
        assert_eq!(req.body, b"hello");
    }

    #[test]
    fn a_chunked_request_is_read() {
        let req = parse("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6;x=y\r\n world\r\n0\r\n\r\n").unwrap();
        assert_eq!(req.body, b"hello world");
    }

    #[test]
    fn short_and_oversized_requests_are_refused() {
        assert!(parse("POST / HTTP/1.1\r\nContent-Length: 10\r\n\r\nshort").is_err());
        assert!(parse(&format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1)).is_err());
        assert!(parse("GET / HTTP/1.1\r\nHost: x").is_err());
    }

    #[test]
    fn a_header_with_a_line_break_is_not_written() {
        let mut out = Vec::new();
        write_head(&mut out, 200, &[("X-A".into(), "ok".into()), ("X-B".into(), "bad\r\nSet-Cookie: x".into())]).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("X-A: ok"));
        assert!(!text.contains("Set-Cookie"));
    }
}
