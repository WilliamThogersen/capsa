use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

pub const MAX_REPLY: u64 = 64 * 1024 * 1024;
const CONTROL_TIMEOUT: Duration = Duration::from_secs(10);
const CALL_TIMEOUT: Duration = Duration::from_mins(10);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    pub name: String,
    pub base_url: String,
    pub upstream: String,
}

pub struct Call {
    pub key: String,
    pub method: String,
    pub path: String,
    pub body: Option<Vec<u8>>,
    pub headers: Vec<(String, String)>,
}

pub struct Reply {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn to_json(&self) -> Value {
        match serde_json::from_slice::<Value>(&self.body) {
            Ok(value) if self.content_type.contains("json") || !self.body.is_empty() => value,
            _ => json!({ "status": self.status, "contentType": self.content_type, "body": String::from_utf8_lossy(&self.body) }),
        }
    }
}

pub struct Gateway {
    port: u16,
    token: Option<String>,
}

impl Gateway {
    pub fn new(port: u16, token: Option<String>) -> Self {
        Self { port, token: token.filter(|t| !t.trim().is_empty()) }
    }

    pub fn from_env(port: u16) -> Self {
        Self::new(port, std::env::var("CAPSA_TOKEN").ok())
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn token(&self) -> Result<&str> {
        self.token.as_deref().context("CAPSA_TOKEN is not set: make a client in the Capsa app (Connect) and give the program its token")
    }

    fn agent(timeout: Duration) -> ureq::Agent {
        ureq::Agent::config_builder().http_status_as_error(false).proxy(None).timeout_global(Some(timeout)).build().into()
    }

    pub fn status(&self) -> Result<Value> {
        control(Self::agent(CONTROL_TIMEOUT).get(&format!("{}/_capsa/status", self.url())).call())
    }

    pub fn keys(&self) -> Result<Vec<KeyInfo>> {
        let value = control(Self::agent(CONTROL_TIMEOUT).get(&format!("{}/_capsa/keys", self.url())).header("Capsa-Token", self.token()?).call())?;
        let keys = value.get("keys").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(keys).context("Capsa sent a key list this version cannot read")
    }

    pub fn keys_json(&self) -> Result<Value> {
        control(Self::agent(CONTROL_TIMEOUT).get(&format!("{}/_capsa/keys", self.url())).header("Capsa-Token", self.token()?).call())
    }

    pub fn request_key(&self, setup: &Value) -> Result<Value> {
        let mut post = Self::agent(CONTROL_TIMEOUT).post(&format!("{}/_capsa/requests", self.url())).header("Content-Type", "application/json");
        if let Ok(token) = self.token() {
            post = post.header("Capsa-Token", token);
        }
        control(post.send(setup.to_string()))
    }

    pub fn call(&self, call: &Call) -> Result<Reply> {
        let path = if call.path.starts_with('/') { call.path.clone() } else { format!("/{}", call.path) };
        let mut request = ureq::http::Request::builder().method(call.method.as_str()).uri(format!("{}/{}{path}", self.url(), call.key)).header("Capsa-Token", self.token()?);
        for (name, value) in &call.headers {
            request = request.header(name, value);
        }
        let agent = Self::agent(CALL_TIMEOUT);
        let response = match &call.body {
            Some(body) => agent.run(request.body(body.as_slice())?),
            None => agent.run(request.body(ureq::SendBody::none())?),
        };
        let mut response = response.map_err(|e| not_running(&e))?;
        let status = response.status().as_u16();
        let content_type = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        let body = response.body_mut().with_config().limit(MAX_REPLY).read_to_vec().context("reading the answer")?;
        Ok(Reply { status, content_type, body })
    }
}

fn not_running(e: &ureq::Error) -> anyhow::Error {
    anyhow::anyhow!("Capsa is not running ({e}); open the Capsa app")
}

fn control(response: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value> {
    let mut response = response.map_err(|e| not_running(&e))?;
    let ok = response.status().is_success();
    let value: Value = response.body_mut().read_json().context("Capsa answered with something that is not JSON")?;
    if ok {
        return Ok(value);
    }
    let message = value.get("error").and_then(Value::as_str).unwrap_or("Capsa refused the request");
    bail!("{}", message.trim_start_matches("capsa: "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_json_reply_stays_json_and_text_is_wrapped() {
        let json_reply = Reply { status: 200, content_type: "application/json".into(), body: br#"{"a":1}"#.to_vec() };
        assert_eq!(json_reply.to_json(), json!({ "a": 1 }));
        let text = Reply { status: 404, content_type: "text/plain".into(), body: b"nope".to_vec() };
        assert_eq!(text.to_json(), json!({ "status": 404, "contentType": "text/plain", "body": "nope" }));
        assert!(!text.ok());
    }

    #[test]
    fn an_empty_token_counts_as_none() {
        assert!(Gateway::new(1, Some("  ".into())).token().is_err());
        assert_eq!(Gateway::new(1, Some("capsa_x".into())).token().unwrap(), "capsa_x");
    }
}
