//! Recorded HTTP exchanges instead of the network (spec §13.1: no live API calls in CI).
//!
//! The file format is the one in `fixtures/http/real/README.md`:
//!
//! ```json
//! { "request": { "method": "GET", "url": "…", "body": … },
//!   "recorded_at": "2026-12-16",
//!   "response": { "status": 200, "headers": { … }, "body": … } }
//! ```
//!
//! A file holds one exchange or `{"exchanges": [ … ]}`. A response body is a JSON value, a
//! string (sent as is), or `{"base64": "…"}` for binary data. A request body is optional; when
//! present it is a JSON value or a string (a form body is compared pair by pair, order ignored).

use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tracing::warn;

use crate::http::{HttpRequest, HttpResponse, Transport, TransportError, canonical_url, redact_url};
use crate::util::form_decode;

/// One recorded request and its answer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Exchange {
    pub request: RecordedRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recorded_at: Option<String>,
    pub response: RecordedResponse,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordedRequest {
    /// `GET` or `POST`.
    pub method: String,
    pub url: String,
    /// JSON value, or a string (raw body). Absent: any body matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordedResponse {
    pub status: u16,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// JSON value, a string (raw body), or `{"base64": "…"}`.
    #[serde(default)]
    pub body: Value,
}

impl Exchange {
    /// A `GET` answered with a JSON body.
    pub fn get_json(url: impl Into<String>, status: u16, body: Value) -> Self {
        Exchange {
            request: RecordedRequest { method: "GET".into(), url: url.into(), body: None },
            recorded_at: None,
            response: RecordedResponse::json(status, body),
        }
    }

    /// A `POST` (with an optional expected body) answered with a JSON body.
    pub fn post_json(url: impl Into<String>, request_body: Option<Value>, status: u16, body: Value) -> Self {
        Exchange {
            request: RecordedRequest { method: "POST".into(), url: url.into(), body: request_body },
            recorded_at: None,
            response: RecordedResponse::json(status, body),
        }
    }

    /// A `GET` answered with binary data.
    pub fn get_bytes(url: impl Into<String>, content_type: &str, bytes: &[u8]) -> Self {
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_owned(), content_type.to_owned());
        Exchange {
            request: RecordedRequest { method: "GET".into(), url: url.into(), body: None },
            recorded_at: None,
            response: RecordedResponse {
                status: 200,
                headers,
                body: serde_json::json!({ "base64": BASE64.encode(bytes) }),
            },
        }
    }

    /// Adds a response header.
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.response.headers.insert(name.to_ascii_lowercase(), value.to_owned());
        self
    }
}

impl RecordedResponse {
    pub fn json(status: u16, body: Value) -> Self {
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_owned(), "application/json".to_owned());
        RecordedResponse { status, headers, body }
    }

    /// The response as the transport returns it.
    pub fn to_http(&self) -> HttpResponse {
        let body = match &self.body {
            Value::Null => Vec::new(),
            Value::String(s) => s.clone().into_bytes(),
            Value::Object(m) if m.len() == 1 && m.get("base64").is_some_and(Value::is_string) => {
                BASE64.decode(m["base64"].as_str().unwrap_or_default()).unwrap_or_default()
            }
            other => serde_json::to_vec(other).unwrap_or_default(),
        };
        let mut headers: Vec<(String, String)> =
            self.headers.iter().map(|(k, v)| (k.to_ascii_lowercase(), v.clone())).collect();
        if !headers.iter().any(|(k, _)| k == "content-type") && !matches!(self.body, Value::Null | Value::String(_)) {
            headers.push(("content-type".into(), "application/json".into()));
        }
        HttpResponse { status: self.status, headers, body }
    }
}

/// A request body normalised for comparison.
#[derive(Clone, Debug, PartialEq)]
enum NormBody {
    Json(Value),
    Form(Vec<(String, String)>),
    Text(String),
}

impl NormBody {
    fn from_bytes(bytes: &[u8]) -> Self {
        if let Ok(v) = serde_json::from_slice::<Value>(bytes) {
            return NormBody::Json(v);
        }
        let text = String::from_utf8_lossy(bytes).into_owned();
        if text.contains('=') && !text.chars().any(char::is_whitespace) {
            let mut pairs = form_decode(&text);
            pairs.sort();
            return NormBody::Form(pairs);
        }
        NormBody::Text(text)
    }

    fn from_recorded(v: &Value) -> Self {
        match v {
            Value::String(s) => NormBody::from_bytes(s.as_bytes()),
            other => NormBody::Json(other.clone()),
        }
    }
}

struct Slot {
    method: String,
    url: String,
    body: Option<NormBody>,
    responses: Vec<RecordedResponse>,
}

#[derive(Default)]
struct ReplayState {
    served: Vec<usize>,
    received: Vec<HttpRequest>,
}

/// Serves recorded exchanges. Matching is method + canonical URL (query order and secret
/// parameters ignored, as for cache keys) + body when the recording has one. Several recordings
/// of the same request are served in order, the last one repeating (record 503, 503, 200).
/// Unmatched requests fail with [`TransportError::NotRecorded`].
#[derive(Default)]
pub struct ReplayTransport {
    slots: Vec<Slot>,
    state: Mutex<ReplayState>,
}

impl ReplayTransport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every `*.json` file under `dir`, recursively, in path order.
    pub fn from_dir(dir: &Path) -> std::io::Result<Self> {
        let mut files = Vec::new();
        collect_json_files(dir, &mut files)?;
        files.sort();
        let mut t = Self::new();
        for file in files {
            for e in read_exchanges(&file)? {
                t.add(e);
            }
        }
        Ok(t)
    }

    pub fn add(&mut self, e: Exchange) {
        let method = e.request.method.trim().to_ascii_uppercase();
        let url = canonical_url(&e.request.url);
        let body = e.request.body.as_ref().map(NormBody::from_recorded);
        if let Some(slot) = self.slots.iter_mut().find(|s| s.method == method && s.url == url && s.body == body) {
            slot.responses.push(e.response);
        } else {
            self.slots.push(Slot { method, url, body, responses: vec![e.response] });
        }
    }

    /// Every request received so far, in order (credentials included: do not log them).
    pub fn received(&self) -> Vec<HttpRequest> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).received.clone()
    }

    /// How many requests were received so far.
    pub fn request_count(&self) -> usize {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).received.len()
    }

    fn respond(&self, req: HttpRequest) -> Result<HttpResponse, TransportError> {
        let method = req.method.as_str();
        let url = canonical_url(&req.url);
        let body = req.body.as_deref().map(NormBody::from_bytes);
        let candidates = || self.slots.iter().enumerate().filter(|(_, s)| s.method == method && s.url == url);
        let index = candidates()
            .find(|(_, s)| s.body.is_some() && s.body == body)
            .or_else(|| candidates().find(|(_, s)| s.body.is_none()))
            .map(|(i, _)| i);
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let redacted = redact_url(&req.url);
        state.received.push(req);
        let Some(i) = index else {
            return Err(TransportError::NotRecorded(format!("{method} {redacted}")));
        };
        if state.served.len() < self.slots.len() {
            state.served.resize(self.slots.len(), 0);
        }
        let slot = &self.slots[i];
        let n = state.served[i];
        state.served[i] += 1;
        Ok(slot.responses[n.min(slot.responses.len() - 1)].to_http())
    }
}

impl Transport for ReplayTransport {
    fn send(
        &self,
        req: HttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, TransportError>> + Send + '_>> {
        let result = self.respond(req);
        Box::pin(async move { result })
    }
}

fn collect_json_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_json_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "json") {
            out.push(path);
        }
    }
    Ok(())
}

fn read_exchanges(file: &Path) -> std::io::Result<Vec<Exchange>> {
    let bytes = std::fs::read(file)?;
    let invalid =
        |e: serde_json::Error| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{}: {e}", file.display()));
    let value: Value = serde_json::from_slice(&bytes).map_err(invalid)?;
    if let Some(list) = value.get("exchanges") {
        return serde_json::from_value(list.clone()).map_err(invalid);
    }
    Ok(vec![serde_json::from_value(value).map_err(invalid)?])
}

/// Wraps another transport and writes each exchange as a file under
/// `<dir>/<source>/`, credentials removed: for re-recording real fixtures by hand.
pub struct RecordingTransport {
    inner: Arc<dyn Transport>,
    dir: PathBuf,
    counter: AtomicU64,
}

impl RecordingTransport {
    pub fn new(inner: Arc<dyn Transport>, dir: impl Into<PathBuf>) -> Self {
        RecordingTransport { inner, dir: dir.into(), counter: AtomicU64::new(0) }
    }
}

impl Transport for RecordingTransport {
    fn send(
        &self,
        req: HttpRequest,
    ) -> Pin<Box<dyn Future<Output = Result<HttpResponse, TransportError>> + Send + '_>> {
        Box::pin(async move {
            let source = req.source;
            let exchange_request = RecordedRequest {
                method: req.method.as_str().to_owned(),
                url: redact_url(&req.url),
                body: req.body.as_deref().map(recorded_request_body),
            };
            let result = self.inner.send(req).await;
            if let Ok(resp) = &result {
                let exchange = Exchange {
                    request: exchange_request,
                    recorded_at: Some(today()),
                    response: recorded_response(resp),
                };
                let n = self.counter.fetch_add(1, Ordering::Relaxed);
                let hash = hex::encode(Sha256::digest(exchange.request.url.as_bytes()));
                let dir = self.dir.join(source.as_str());
                let path = dir.join(format!("{}-{n:04}-{}.json", std::process::id(), &hash[..8]));
                let written = async {
                    tokio::fs::create_dir_all(&dir).await?;
                    let json = serde_json::to_vec_pretty(&exchange).map_err(std::io::Error::other)?;
                    tokio::fs::write(&path, json).await
                };
                if let Err(e) = written.await {
                    warn!(path = %path.display(), error = %e, "recording transport: write failed");
                }
            }
            result
        })
    }
}

fn recorded_request_body(body: &[u8]) -> Value {
    match serde_json::from_slice::<Value>(body) {
        Ok(v) => v,
        Err(_) => match std::str::from_utf8(body) {
            Ok(s) => Value::String(s.to_owned()),
            Err(_) => serde_json::json!({ "base64": BASE64.encode(body) }),
        },
    }
}

fn recorded_response(resp: &HttpResponse) -> RecordedResponse {
    let headers: BTreeMap<String, String> = resp
        .headers
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("set-cookie"))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
        .collect();
    let content_type = resp.header("content-type").unwrap_or_default().to_ascii_lowercase();
    let body = if content_type.contains("json")
        && let Ok(v) = serde_json::from_slice::<Value>(&resp.body)
    {
        v
    } else if (content_type.starts_with("text/") || content_type.contains("json") || content_type.is_empty())
        && let Ok(s) = std::str::from_utf8(&resp.body)
    {
        Value::String(s.to_owned())
    } else {
        serde_json::json!({ "base64": BASE64.encode(&resp.body) })
    };
    RecordedResponse { status: resp.status, headers, body }
}

fn today() -> String {
    let d = time::OffsetDateTime::now_utc().date();
    format!("{:04}-{:02}-{:02}", d.year(), u8::from(d.month()), d.day())
}
