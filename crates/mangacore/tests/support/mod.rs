//! Self-hosted mock HTTP/1.1 test harness and Metric 12.7 reporter (R4 compliant).
//!
//! Zero external test-server dependencies: runs directly on `tokio::net::TcpListener`,
//! synthesizes valid raster page images via the `image` crate, and tracks requests for
//! latency, rate-limit, conditional-GET, and acquisition-quality assertions.

#![allow(
    dead_code,
    reason = "shared test harness helpers are selectively used across integration test crates"
)]

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use image::{ImageBuffer, ImageFormat, Rgb};
use mangacore::{HttpClient, HttpPolicy};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use url::Url;

/// Incoming HTTP request parsed by [`MockServer`].
#[derive(Debug, Clone)]
pub(crate) struct MockRequest {
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

impl MockRequest {
    #[must_use]
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
    }
}

/// Outgoing HTTP response returned by a [`MockServer`] route.
#[derive(Debug, Clone)]
pub(crate) struct MockResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl MockResponse {
    #[must_use]
    pub(crate) fn html(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: body.into().into_bytes(),
        }
    }

    #[must_use]
    pub(crate) fn json(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "application/json; charset=utf-8".to_owned(),
            )],
            body: body.into().into_bytes(),
        }
    }

    #[must_use]
    pub(crate) fn xml(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "application/xml; charset=utf-8".to_owned(),
            )],
            body: body.into().into_bytes(),
        }
    }

    #[must_use]
    pub(crate) fn text(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/plain; charset=utf-8".to_owned(),
            )],
            body: body.into().into_bytes(),
        }
    }

    #[must_use]
    pub(crate) fn png(bytes: Vec<u8>) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
            body: bytes,
        }
    }

    #[must_use]
    pub(crate) fn jpeg(bytes: Vec<u8>) -> Self {
        Self {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "image/jpeg".to_owned())],
            body: bytes,
        }
    }

    #[must_use]
    pub(crate) fn status_only(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn redirect(status: u16, location: impl Into<String>) -> Self {
        Self {
            status,
            headers: vec![("Location".to_owned(), location.into())],
            body: Vec::new(),
        }
    }

    #[must_use]
    pub(crate) fn with_header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((key.into(), value.into()));
        self
    }

    #[must_use]
    pub(crate) fn with_status(mut self, status: u16) -> Self {
        self.status = status;
        self
    }
}

/// Recorded request metadata captured by [`MockServer`].
#[derive(Debug, Clone)]
pub(crate) struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub query: Option<String>,
    pub headers: BTreeMap<String, String>,
    pub elapsed_ms: u64,
}

type RouteHandler = Arc<dyn Fn(&MockRequest) -> MockResponse + Send + Sync>;

/// Local loopback HTTP/1.1 mock server for R4 clean fixtures.
pub(crate) struct MockServer {
    base_url: Url,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    task: JoinHandle<()>,
}

impl MockServer {
    /// Spawns a mock server backed by a custom route dispatch closure.
    ///
    /// # Panics
    ///
    /// Panics if loopback socket binding fails in the test environment.
    pub(crate) async fn start<F>(handler: F) -> Self
    where
        F: Fn(&MockRequest) -> MockResponse + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback mock server");
        let addr = listener.local_addr().expect("mock server local_addr");
        let base_url = Url::parse(&format!("http://{addr}")).expect("valid loopback url");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let reqs_clone = Arc::clone(&requests);
        let handler: RouteHandler = Arc::new(handler);
        let started = Instant::now();

        let task = tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let h = Arc::clone(&handler);
                let r = Arc::clone(&reqs_clone);
                tokio::spawn(async move {
                    let _ = handle_connection(stream, h, r, started).await;
                });
            }
        });

        Self {
            base_url,
            requests,
            task,
        }
    }

    #[must_use]
    pub(crate) fn base_url(&self) -> &Url {
        &self.base_url
    }

    #[must_use]
    pub(crate) fn url(&self, path: &str) -> Url {
        self.base_url
            .join(path)
            .expect("valid relative mock server path")
    }

    #[must_use]
    pub(crate) fn requests(&self) -> Vec<RecordedRequest> {
        self.requests
            .lock()
            .expect("requests mutex poisoned")
            .clone()
    }

    #[must_use]
    pub(crate) fn request_count(&self) -> usize {
        self.requests.lock().expect("requests mutex poisoned").len()
    }

    pub(crate) fn clear_requests(&self) {
        self.requests
            .lock()
            .expect("requests mutex poisoned")
            .clear();
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Builds an [`HttpClient`] permitted to talk to loopback mock servers (debug/test only).
#[must_use]
pub(crate) fn local_test_http_client() -> HttpClient {
    HttpClient::with_policy(HttpPolicy {
        timeout: Duration::from_secs(10),
        max_conn_per_host: 8,
        allow_local_sources: true,
        ..HttpPolicy::default()
    })
    .expect("construct local test HttpClient")
}

/// Synthesizes a valid non-solid-color PNG image of dimensions `width x height`.
#[must_use]
pub(crate) fn generate_test_png(width: u32, height: u32, seed: u8) -> Vec<u8> {
    let img = build_synthetic_pattern_rgb(width, height, seed);
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .expect("encode synthetic PNG");
    out
}

/// Synthesizes a valid non-solid-color JPEG image of dimensions `width x height`.
#[must_use]
pub(crate) fn generate_test_jpeg(width: u32, height: u32, seed: u8) -> Vec<u8> {
    let img = build_synthetic_pattern_rgb(width, height, seed);
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
        .expect("encode synthetic JPEG");
    out
}

fn build_synthetic_pattern_rgb(width: u32, height: u32, seed: u8) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    ImageBuffer::from_fn(width, height, |x, y| {
        let r =
            u8::try_from((x.wrapping_mul(3) + u32::from(seed).wrapping_mul(29)) % 251).unwrap_or(0);
        let g =
            u8::try_from((y.wrapping_mul(5) + u32::from(seed).wrapping_mul(17)) % 241).unwrap_or(0);
        let b = u8::try_from(((x ^ y).wrapping_add(u32::from(seed).wrapping_mul(13))) % 239)
            .unwrap_or(0);
        Rgb([r, g, b])
    })
}

/// Workflow section 12.7 per-fixture quality metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Metric127Fixture {
    pub fixture_id: String,
    pub card_completeness_ratio: f64,
    pub series_found: usize,
    pub series_expected: usize,
    pub valid_chapter_list_ratio: f64,
    pub chapter_images_acquired_ratio: f64,
    pub winning_layer: String,
    pub layer_timings_ms: BTreeMap<String, u64>,
    pub candidates_per_filter_stage: BTreeMap<String, usize>,
    pub passed: bool,
}

/// Writes Metric 12.7 JSON output into `target/metrics-12-7/<suite>.json` (never committed).
pub(crate) fn write_metric_127_suite(suite_name: &str, fixtures: &[Metric127Fixture]) -> PathBuf {
    let target_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("metrics-12-7");
    std::fs::create_dir_all(&target_dir).expect("create target metrics-12-7 dir");
    let path = target_dir.join(format!("{suite_name}.json"));
    let json = serde_json::to_string_pretty(fixtures).expect("serialize Metric127Fixture suite");
    std::fs::write(&path, json).expect("write Metric127Fixture json");
    path
}

async fn handle_connection(
    mut stream: TcpStream,
    handler: RouteHandler,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    started: Instant,
) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0_u8; 2048];
    let header_end = loop {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() > 256 * 1024 {
            return Ok(());
        }
    };

    let head_str = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head_str.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_ascii_uppercase();
    let target = parts.next().unwrap_or("/");
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_owned(), Some(q.to_owned())),
        None => (target.to_owned(), None),
    };

    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }

    let content_length = headers
        .get("content-length")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = buf
        .get(body_start..body_start.saturating_add(content_length).min(buf.len()))
        .unwrap_or(&[])
        .to_vec();

    let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    requests
        .lock()
        .expect("requests mutex poisoned")
        .push(RecordedRequest {
            method: method.clone(),
            path: path.clone(),
            query: query.clone(),
            headers: headers.clone(),
            elapsed_ms,
        });

    let req = MockRequest {
        method: method.clone(),
        path,
        query,
        headers,
        body,
    };
    let mut resp = handler(&req);
    apply_byte_range(&req, &mut resp);
    write_mock_response(&mut stream, &method, &resp).await
}

fn apply_byte_range(req: &MockRequest, resp: &mut MockResponse) {
    if resp.status == 200
        && let Some(range) = req.header("range")
        && let Some((start, end)) = parse_byte_range(range, resp.body.len())
    {
        let total = resp.body.len();
        resp.body = resp.body[start..=end].to_vec();
        resp.status = 206;
        resp.headers.push((
            "Content-Range".to_owned(),
            format!("bytes {start}-{end}/{total}"),
        ));
    }
}

async fn write_mock_response(
    stream: &mut TcpStream,
    method: &str,
    resp: &MockResponse,
) -> std::io::Result<()> {
    let reason = status_reason(resp.status);
    let body_to_send: &[u8] = if method == "HEAD" || resp.status == 304 || resp.status == 204 {
        &[]
    } else {
        &resp.body
    };
    let mut raw = format!("HTTP/1.1 {} {reason}\r\n", resp.status).into_bytes();
    let mut has_len = false;
    for (k, v) in &resp.headers {
        if k.eq_ignore_ascii_case("content-length") {
            has_len = true;
        }
        raw.extend_from_slice(format!("{k}: {v}\r\n").as_bytes());
    }
    if !has_len {
        raw.extend_from_slice(format!("Content-Length: {}\r\n", resp.body.len()).as_bytes());
    }
    raw.extend_from_slice(b"Connection: close\r\n\r\n");
    raw.extend_from_slice(body_to_send);
    stream.write_all(&raw).await?;
    stream.shutdown().await?;
    Ok(())
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_byte_range(header: &str, total: usize) -> Option<(usize, usize)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let (s, e) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    let start = s.trim().parse::<usize>().ok()?;
    if start >= total {
        return None;
    }
    let end = if e.trim().is_empty() {
        total - 1
    } else {
        e.trim().parse::<usize>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

fn status_reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        308 => "Permanent Redirect",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        410 => "Gone",
        429 => "Too Many Requests",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}
