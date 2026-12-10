use crate::core::presets::probe_for;
use crate::core::redact::Redactor;
use crate::core::vault::Key;
use crate::gateway::forward::Upstream;
use crate::gateway::http::Incoming;
use std::io::Read as _;
use std::time::Instant;

const PREVIEW: u64 = 1200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probed {
    pub method: &'static str,
    pub path: &'static str,
    pub status: Option<u16>,
    pub ms: u64,
    pub body: String,
}

impl Probed {
    pub fn verdict(&self) -> &'static str {
        match self.status {
            Some(200..=299) => "The key works.",
            Some(401 | 403) => "The API refused the key. Check that it is right and has access.",
            Some(404) => "The API answered, but this test path does not exist. The key may still work.",
            Some(_) => "The API answered with an error. Read the reply below.",
            None => "Capsa could not reach the API.",
        }
    }
}

pub fn probe(key: &Key) -> Probed {
    let probe = probe_for(key);
    let mut headers: Vec<(String, String)> = probe.headers.iter().map(|(n, v)| ((*n).to_string(), (*v).to_string())).collect();
    if !headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("user-agent")) {
        headers.push(("User-Agent".to_string(), "Capsa".to_string()));
    }
    let request = Incoming { method: probe.method.to_string(), target: probe.path.to_string(), headers, body: probe.body.map_or_default(|b| b.as_bytes().to_vec()) };
    let started = Instant::now();
    let upstream = Upstream::new();
    let (credential, result) = match upstream.credential(key) {
        Ok(credential) => {
            let result = upstream.send(key, &credential, &request, probe.path);
            (credential, result)
        }
        Err(e) => (String::new(), Err(e)),
    };
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut redactor = Redactor::new(&[&key.secret, &credential], &key.name);
    let (status, body) = match result {
        Ok(response) => {
            let status = response.status().as_u16();
            let mut bytes = Vec::new();
            let _ = response.into_body().into_reader().take(PREVIEW).read_to_end(&mut bytes);
            (Some(status), redactor.text(&String::from_utf8_lossy(&bytes)))
        }
        Err(e) => (None, redactor.text(&format!("{e:#}"))),
    };
    Probed { method: probe.method, path: probe.path, status, ms, body }
}
