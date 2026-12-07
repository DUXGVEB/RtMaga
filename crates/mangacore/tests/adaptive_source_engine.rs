//! Offline integration tests for the domain-agnostic Adaptive Source Engine:
//! - Tier 0 profile fast-path (cached CSS selectors & learned `api_template`)
//! - Dual-keyed mirror auto-inheritance (`host` + `dom_skeleton_hash`)
//! - Tier 2 structural scoring (tight containers, `.gif` / `/ad/` CDN safe, hyphenated chapters)
//! - Tier 3 XHR JSON interception -> `api_template` learning -> pure Rust HTTP on subsequent runs
//! - Tier 3 sliding-window Canvas WebP streaming via `Tier3PageSink`
//! - Self-healing `stale` flag, max-1 re-learn budget, and HTTP 429 `Retry-After` cooldown
//! - Generic catalog/search via learned `search_url_template` and `catalog_api_template`

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use bytes::Bytes;
use mangacore::{
    CANVAS_CACHE_SCHEME_PREFIX, CancellationToken, CapturedXhrJson, CatalogApiTemplate, CmsKind,
    HeadlessPolicy, HttpClient, HttpPolicy, InMemoryProfileStore, InteractiveSessionMode,
    NoopTier3Backend, NullPageSink, ProfileStore, ProfileStrategy, ProxyConfig, ProxyEndpoint,
    ProxyProtocol, Registry, RequestPriority, Resolved, ScrapeError, SiteProfile,
    StreamedCanvasPage, Tier3BrowserBackend, Tier3Mode, Tier3Output, Tier3PageSink, Tier3Request,
    browse_or_search_with_profile, canvas_page_cache_uri, current_profile_ts,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use url::Url;

type MockResponse = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Vec<(&'static str, &'static str)>,
);

async fn spawn_mock_http_proxy(
    responses: Vec<MockResponse>,
) -> (HttpClient, tokio::task::JoinHandle<()>, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock proxy port");
    let addr = listener.local_addr().expect("read mock proxy addr");
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_srv = Arc::clone(&hits);

    let handle = tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            hits_srv.fetch_add(1, Ordering::Relaxed);
            let mut buf = [0_u8; 8192];
            let read_len = sock.read(&mut buf).await.unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..read_len]);
            let matched = responses
                .iter()
                .find(|(needle, _, _, _, _)| req.contains(*needle));
            let (status, ct, body, extra_headers) = match matched {
                Some((_, status_line, ctype, body_str, extra_hdrs)) => {
                    (*status_line, *ctype, *body_str, extra_hdrs.as_slice())
                }
                None => ("404 Not Found", "text/html", "<h1>404</h1>", &[][..]),
            };
            let mut resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n",
                body.len()
            );
            for (k, v) in extra_headers {
                resp.push_str(k);
                resp.push_str(": ");
                resp.push_str(v);
                resp.push_str("\r\n");
            }
            resp.push_str("\r\n");
            resp.push_str(body);
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.flush().await;
        }
    });

    let ep = ProxyEndpoint {
        protocol: ProxyProtocol::Http,
        host: "127.0.0.1".to_owned(),
        port: addr.port(),
        username: None,
        password: None,
    };
    let client = HttpClient::with_policy(HttpPolicy {
        proxy: ProxyConfig {
            enabled: true,
            default_proxy: ep,
            allow_direct_fallback: false,
            domain_rules: Vec::new(),
        },
        ..HttpPolicy::default()
    })
    .expect("construct mock proxy HttpClient");

    (client, handle, hits)
}

#[derive(Debug)]
struct MockXhrTier3Backend {
    calls: Arc<AtomicUsize>,
    xhr_url: String,
    xhr_body: String,
}

#[async_trait]
impl Tier3BrowserBackend for MockXhrTier3Backend {
    fn is_available(&self) -> bool {
        true
    }

    async fn extract(
        &self,
        req: Tier3Request,
        _http: &HttpClient,
        _sink: Arc<dyn Tier3PageSink>,
        _cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(Tier3Output {
            final_url: req.url,
            rendered_html: "<html><body><div id='app'></div></body></html>".to_owned(),
            captured_xhr: vec![CapturedXhrJson {
                url: Url::parse(&self.xhr_url).expect("valid mock xhr url"),
                method: "GET".to_owned(),
                status: 200,
                headers: BTreeMap::new(),
                body: self.xhr_body.clone(),
            }],
            canvas_pages_streamed: 0,
            partial: false,
            canvas_selector_detected: None,
            captured_image_urls: Vec::new(),
            layout_dom_images: Vec::new(),
            harvested_user_agent: None,
            access_gate_detected: None,
        })
    }

    async fn open_interactive(
        &self,
        _url: &Url,
        _mode: InteractiveSessionMode,
        _http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        Ok(())
    }
}

#[derive(Debug)]
struct MockCanvasTier3Backend {
    calls: Arc<AtomicUsize>,
    page_count: usize,
}

#[async_trait]
impl Tier3BrowserBackend for MockCanvasTier3Backend {
    fn is_available(&self) -> bool {
        true
    }

    async fn extract(
        &self,
        req: Tier3Request,
        _http: &HttpClient,
        sink: Arc<dyn Tier3PageSink>,
        _cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(
            req.mode,
            Tier3Mode::CanvasStream,
            "canvas page must invoke Tier 3 in CanvasStream mode"
        );
        for idx in 0..self.page_count {
            sink.on_canvas_page(StreamedCanvasPage {
                page_index: idx,
                total_hint: Some(self.page_count),
                webp_bytes: Bytes::from_static(b"RIFF\x10\x00\x00\x00WEBPVP8 \x04\x00\x00\x00fake"),
                mime_type: "image/webp".to_owned(),
                capture_kind: mangacore::PageCaptureKind::CanvasWebp,
            })
            .await?;
        }
        Ok(Tier3Output {
            final_url: req.url,
            rendered_html: String::new(),
            captured_xhr: Vec::new(),
            canvas_pages_streamed: self.page_count,
            partial: false,
            canvas_selector_detected: Some("canvas.reader-page".to_owned()),
            captured_image_urls: Vec::new(),
            layout_dom_images: Vec::new(),
            harvested_user_agent: None,
            access_gate_detected: None,
        })
    }

    async fn open_interactive(
        &self,
        _url: &Url,
        _mode: InteractiveSessionMode,
        _http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        Ok(())
    }
}

#[derive(Debug, Default)]
struct RecordingPageSink {
    pages: Mutex<Vec<usize>>,
}

#[async_trait]
impl Tier3PageSink for RecordingPageSink {
    async fn on_canvas_page(&self, page: StreamedCanvasPage) -> Result<(), ScrapeError> {
        self.pages.lock().await.push(page.page_index);
        Ok(())
    }
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Tier 2 learning, mirror inheritance, and edge-case assertions"
)]
async fn tier2_learns_profile_inherits_on_mirror_and_preserves_gif_ad_paths_and_hyphens() {
    let manga_html = r#"<!doctype html>
    <html><head><title>Iron Horizon</title></head><body>
      <h1>Iron Horizon</h1>
      <div class="chapter-list">
        <a href="/series/iron-horizon/chapter-10-5">Chapter 10-5 - Epilogue</a>
        <a href="/series/iron-horizon/chapter-2">Chapter 2</a>
        <a href="/series/iron-horizon/chapter-1">Chapter 1</a>
      </div>
    </body></html>"#;

    let chapter_html = r#"<!doctype html>
    <html><head><title>Iron Horizon Chapter 2</title></head><body>
      <div class="page-wrapper">
        <div class="sidebar-promo"><img src="https://ads.example/banner.jpg" /></div>
        <main class="reader-strip">
          <img data-src="https://cdn.example/ad/iron/2/01.webp" src="/placeholder.svg" />
          <img data-src="https://cdn.example/ad/iron/2/02.gif" src="/placeholder.svg" />
          <img data-src="https://cdn.example/ad/iron/2/03.webp" src="/placeholder.svg" />
        </main>
        <nav class="chapter-nav">
          <a rel="prev" href="/series/iron-horizon/chapter-1">Prev</a>
          <a rel="next" href="/series/iron-horizon/chapter-10-5">Next</a>
        </nav>
      </div>
    </body></html>"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "alpha-origin.example/series/iron-horizon/chapter-2",
            "200 OK",
            "text/html; charset=utf-8",
            chapter_html,
            Vec::new(),
        ),
        (
            "alpha-mirror.example/series/iron-horizon/chapter-2",
            "200 OK",
            "text/html; charset=utf-8",
            chapter_html,
            Vec::new(),
        ),
        (
            "alpha-origin.example/series/iron-horizon",
            "200 OK",
            "text/html; charset=utf-8",
            manga_html,
            Vec::new(),
        ),
    ])
    .await;

    let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let registry =
        Registry::with_adaptive(client, Arc::clone(&profiles), Arc::new(NoopTier3Backend));

    // 1. Resolve manga series and ensure hyphenated chapter number (10-5 -> 10.5) is intact.
    let resolved = registry
        .resolve(
            "http://alpha-origin.example/series/iron-horizon",
            HeadlessPolicy::Disabled,
        )
        .await
        .expect("series page must resolve via Tier 2");
    let Resolved::Manga(manga) = resolved else {
        panic!("expected Resolved::Manga for series page");
    };
    assert_eq!(manga.chapters.len(), 3, "must find all 3 chapters");
    assert!(
        manga
            .chapters
            .iter()
            .any(|c| c.number.is_some_and(|n| (n - 10.5).abs() < 0.01)),
        "hyphenated chapter 10-5 must parse as 10.5 without corruption"
    );

    // 2. Fetch chapter on alpha-origin.example: learns selector + allows .gif and /ad/ CDN path.
    let ch_url =
        Url::parse("http://alpha-origin.example/series/iron-horizon/chapter-2").expect("url");
    let ch = registry
        .chapter(&ch_url, HeadlessPolicy::Disabled)
        .await
        .expect("chapter must resolve via Tier 2");
    assert_eq!(
        ch.images.len(),
        3,
        "must preserve valid /ad/ CDN images and .gif page while excluding outer sidebar banner"
    );
    assert!(
        ch.images
            .iter()
            .any(|img| img.url.as_str().ends_with("/02.gif")),
        "valid .gif manga page must not be hard-blocked"
    );
    assert!(
        ch.prev.is_some() && ch.next.is_some(),
        "prev and next chapter links must be inferred"
    );

    let learned = profiles
        .get_by_host("alpha-origin.example")
        .await
        .expect("profile lookup")
        .expect("SiteProfile must be persisted for alpha-origin.example");
    assert!(
        learned.chapter_skeleton_hash.is_some(),
        "chapter skeleton hash must be persisted for mirror matching"
    );

    // 3. Fetch same DOM structure on a brand-new mirror domain -> inherits profile automatically!
    let mirror_url =
        Url::parse("http://alpha-mirror.example/series/iron-horizon/chapter-2").expect("url");
    let mirror_ch = registry
        .chapter(&mirror_url, HeadlessPolicy::Disabled)
        .await
        .expect("mirror chapter must resolve via inherited profile");
    assert_eq!(
        mirror_ch.images.len(),
        3,
        "mirror must extract identical 3 pages"
    );
    let mirror_profile = profiles
        .get_by_host("alpha-mirror.example")
        .await
        .expect("mirror lookup")
        .expect("mirror host must receive cloned SiteProfile");
    assert_eq!(
        mirror_profile.chapter_skeleton_hash, learned.chapter_skeleton_hash,
        "mirror profile must inherit skeleton hash"
    );

    server.abort();
}

#[tokio::test]
async fn tier3_xhr_learns_api_template_and_subsequent_chapters_run_pure_http() {
    let spa_shell = r#"<!doctype html><html><head><title>SPA Reader</title></head><body><div id="__next"></div><script src="/app.js"></script></body></html>"#;
    let api_ch_1 = r#"{"data":{"pages":[{"url":"https://cdn.example/c1/01.webp"},{"url":"https://cdn.example/c1/02.webp"}]}}"#;
    let api_ch_2 = r#"{"data":{"pages":[{"url":"https://cdn.example/c2/01.webp"},{"url":"https://cdn.example/c2/02.webp"},{"url":"https://cdn.example/c2/03.webp"}]}}"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "api.spa-manga.example/v1/chapters/ch-101",
            "200 OK",
            "application/json",
            api_ch_1,
            Vec::new(),
        ),
        (
            "api.spa-manga.example/v1/chapters/ch-102",
            "200 OK",
            "application/json",
            api_ch_2,
            Vec::new(),
        ),
        (
            "spa-manga.example/read/ch-101",
            "200 OK",
            "text/html; charset=utf-8",
            spa_shell,
            Vec::new(),
        ),
        (
            "spa-manga.example/read/ch-102",
            "200 OK",
            "text/html; charset=utf-8",
            spa_shell,
            Vec::new(),
        ),
    ])
    .await;

    let tier3_calls = Arc::new(AtomicUsize::new(0));
    let tier3 = Arc::new(MockXhrTier3Backend {
        calls: Arc::clone(&tier3_calls),
        xhr_url: "http://api.spa-manga.example/v1/chapters/ch-101".to_owned(),
        xhr_body: api_ch_1.to_owned(),
    });
    let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let registry = Registry::with_adaptive(client, Arc::clone(&profiles), tier3);

    // Chapter 1: SPA shell fails Tiers 0-2 -> triggers Tier 3 once -> captures XHR JSON -> learns api_template.
    let ch1_url = Url::parse("http://spa-manga.example/read/ch-101").expect("url");
    let ch1 = registry
        .chapter(&ch1_url, HeadlessPolicy::Enabled)
        .await
        .expect("SPA chapter 1 must resolve via Tier 3 XHR");
    assert_eq!(ch1.images.len(), 2, "chapter 1 must have 2 pages");
    assert_eq!(
        tier3_calls.load(Ordering::Relaxed),
        1,
        "Tier 3 must run exactly once to learn API template"
    );

    let learned = profiles
        .get_by_host("spa-manga.example")
        .await
        .expect("lookup")
        .expect("learned profile must exist");
    assert_eq!(
        learned.strategy,
        ProfileStrategy::Api,
        "profile strategy must upgrade to Api"
    );
    assert!(
        learned
            .api_template
            .as_ref()
            .and_then(|t| t.chapter_pages.as_ref())
            .is_some(),
        "chapter api_template must be learned from XHR"
    );

    // Chapter 2: executes via Tier 0 pure Rust HTTP api_template without waking Tier 3!
    let ch2_url = Url::parse("http://spa-manga.example/read/ch-102").expect("url");
    let ch2 = registry
        .chapter(&ch2_url, HeadlessPolicy::Enabled)
        .await
        .expect("SPA chapter 2 must resolve via learned Tier 0 API template");
    assert_eq!(ch2.images.len(), 3, "chapter 2 must return 3 API pages");
    assert_eq!(
        tier3_calls.load(Ordering::Relaxed),
        1,
        "Tier 3 must NOT be invoked again once api_template is learned"
    );

    server.abort();
}

#[tokio::test]
async fn tier3_canvas_streams_webp_pages_incrementally_and_emits_canvas_cache_uris() {
    let canvas_html = r#"<!doctype html>
    <html><head><title>Scrambled Canvas Ch 1</title></head><body>
      <div class="viewer">
        <canvas class="reader-page" width="800" height="1200"></canvas>
        <canvas class="reader-page" width="800" height="1200"></canvas>
      </div>
      <script>ctx.drawImage(img, 0, 0, 100, 100, 0, 0, 100, 100);</script>
    </body></html>"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![(
        "canvas-site.example/ch/9",
        "200 OK",
        "text/html; charset=utf-8",
        canvas_html,
        Vec::new(),
    )])
    .await;

    let tier3_calls = Arc::new(AtomicUsize::new(0));
    let tier3 = Arc::new(MockCanvasTier3Backend {
        calls: Arc::clone(&tier3_calls),
        page_count: 3,
    });
    let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let registry = Registry::with_adaptive(client, Arc::clone(&profiles), tier3);

    let sink = Arc::new(RecordingPageSink::default());
    let sink_cloned = Arc::clone(&sink);
    let sink_dyn: Arc<dyn Tier3PageSink> = sink_cloned;
    let url = Url::parse("http://canvas-site.example/ch/9").expect("url");
    let (ch, _report) = registry
        .chapter_with_stream(
            &url,
            HeadlessPolicy::Enabled,
            RequestPriority::Foreground,
            Some(CancellationToken::new()),
            sink_dyn,
        )
        .await
        .expect("canvas chapter must stream via Tier 3");

    assert_eq!(
        ch.images.len(),
        3,
        "chapter must list 3 streamed canvas pages"
    );
    assert_eq!(
        *sink.pages.lock().await,
        vec![0, 1, 2],
        "sink must receive pages sequentially"
    );
    assert!(
        ch.images[0]
            .url
            .as_str()
            .starts_with(CANVAS_CACHE_SCHEME_PREFIX),
        "canvas page URL must use cache-only rtmaga-canvas:// scheme"
    );
    assert_eq!(
        ch.images[1].url.as_str(),
        canvas_page_cache_uri(&url, 1),
        "canvas page URI must match deterministic cache key helper"
    );

    let learned = profiles
        .get_by_host("canvas-site.example")
        .await
        .expect("lookup")
        .expect("canvas site profile must be saved");
    assert_eq!(
        learned.strategy,
        ProfileStrategy::Tier3Canvas,
        "profile strategy must be Tier3Canvas"
    );
    assert_eq!(
        learned.selectors.chapter_canvas_selector.as_deref(),
        Some("canvas.reader-page"),
        "detected canvas selector must be saved"
    );

    server.abort();
}

#[tokio::test]
async fn self_healing_flags_stale_on_broken_profile_and_respects_429_retry_after() {
    let healed_html = r#"<!doctype html><html><head><title>Healed Chapter 1</title></head><body><main class="reading-content">
        <img src="https://cdn.example/healed/01.jpg" />
        <img src="https://cdn.example/healed/02.jpg" />
        <img src="https://cdn.example/healed/03.jpg" />
    </main></body></html>"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "heal.example/chapter-1",
            "200 OK",
            "text/html; charset=utf-8",
            healed_html,
            Vec::new(),
        ),
        (
            "throttled.example/chapter-1",
            "429 Too Many Requests",
            "text/plain",
            "slow down",
            vec![("Retry-After", "1")],
        ),
    ])
    .await;

    let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    // Pre-seed a broken Tier 0 profile pointing at a nonexistent selector.
    let mut bad_profile = SiteProfile::new("heal.example", current_profile_ts());
    bad_profile.strategy = ProfileStrategy::Html;
    bad_profile.selectors.chapter_image_container = Some(".removed-old-container".to_owned());
    bad_profile.confidence = 0.90;
    profiles
        .upsert(&bad_profile)
        .await
        .expect("seed bad profile");

    let registry =
        Registry::with_adaptive(client, Arc::clone(&profiles), Arc::new(NoopTier3Backend));

    // 1. Broken Tier 0 selector must mark stale, re-learn once via Tier 2, and succeed!
    let heal_url = Url::parse("http://heal.example/chapter-1").expect("url");
    let ch = registry
        .chapter(&heal_url, HeadlessPolicy::Disabled)
        .await
        .expect("broken profile must self-heal via 1x re-learn");
    assert_eq!(ch.images.len(), 3, "self-healed chapter must find 3 pages");
    let healed_profile = profiles
        .get_by_host("heal.example")
        .await
        .expect("lookup")
        .expect("healed profile must exist");
    assert!(
        !healed_profile.stale,
        "healed profile must clear stale flag after successful re-learn"
    );

    // 2. HTTP 429 with Retry-After must populate cooldown_until on SiteProfile.
    let rate_url = Url::parse("http://throttled.example/chapter-1").expect("url");
    let err = registry
        .chapter_with_stream(
            &rate_url,
            HeadlessPolicy::Disabled,
            RequestPriority::Foreground,
            Some(CancellationToken::new()),
            Arc::new(NullPageSink),
        )
        .await
        .expect_err("429 response must return error");
    assert!(
        matches!(
            err.0,
            ScrapeError::RateLimited { .. } | ScrapeError::HttpStatus { status: 429, .. }
        ),
        "must classify 429 response cleanly, got {:?}",
        err.0
    );
    let throttled_profile = profiles
        .get_by_host("throttled.example")
        .await
        .expect("lookup")
        .expect("throttled host must store cooldown profile");
    assert!(
        throttled_profile.cooldown_until > current_profile_ts(),
        "429 Retry-After must persist future cooldown_until to prevent retry loops"
    );

    server.abort();
}

#[tokio::test]
async fn generic_catalog_uses_learned_catalog_api_template_and_degrades_cleanly() {
    let catalog_json = r#"{"items":[
        {"url":"http://catalog.example/manga/sky-blade","title":"Sky Blade","cover":"https://cdn.example/sky.jpg"},
        {"url":"http://catalog.example/manga/dusk-mage","title":"Dusk Mage","cover":"https://cdn.example/dusk.jpg"}
    ]}"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![(
        "catalog.example/api/search?q=sky&page=1",
        "200 OK",
        "application/json",
        catalog_json,
        Vec::new(),
    )])
    .await;

    let mut profile = SiteProfile::new("catalog.example", current_profile_ts());
    profile.catalog_api_template = Some(CatalogApiTemplate {
        method: "GET".to_owned(),
        url_template: "http://catalog.example/api/search?q={query}&page={page}".to_owned(),
        items_pointer: Some("/items".to_owned()),
        url_field: Some("url".to_owned()),
        title_field: Some("title".to_owned()),
        cover_field: Some("cover".to_owned()),
        item_url_template: None,
    });

    let root = Url::parse("http://catalog.example/").expect("url");
    let page = browse_or_search_with_profile(
        &client,
        Some(&profile),
        CmsKind::UniversalHeuristic,
        &root,
        None,
        Some("sky"),
        1,
    )
    .await
    .expect("learned catalog_api_template must return CatalogPage");
    assert_eq!(page.entries.len(), 2, "must parse both catalog API items");
    assert_eq!(page.entries[0].title, "Sky Blade", "first title must match");
    assert!(
        page.pagination.next_url.is_some(),
        "catalog_api_template with {{page}} placeholder must populate next_url pagination"
    );
    assert!(
        page.pagination.page_url_template.is_some(),
        "catalog_api_template with {{page}} placeholder must populate page_url_template"
    );

    server.abort();
}

#[derive(Debug)]
struct RedirectingCanvasTier3Backend {
    redirect_to: Url,
    page_count: usize,
}

#[async_trait]
impl Tier3BrowserBackend for RedirectingCanvasTier3Backend {
    fn is_available(&self) -> bool {
        true
    }

    async fn extract(
        &self,
        _req: Tier3Request,
        _http: &HttpClient,
        sink: Arc<dyn Tier3PageSink>,
        _cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError> {
        for idx in 0..self.page_count {
            sink.on_canvas_page(StreamedCanvasPage {
                page_index: idx,
                total_hint: Some(self.page_count),
                webp_bytes: Bytes::from_static(b"RIFF\x10\x00\x00\x00WEBPVP8 \x04\x00\x00\x00fake"),
                mime_type: "image/webp".to_owned(),
                capture_kind: mangacore::PageCaptureKind::CanvasWebp,
            })
            .await?;
        }
        Ok(Tier3Output {
            final_url: self.redirect_to.clone(),
            rendered_html: r#"<html><head><title>Canvas Ch 9</title></head><body><a rel="next" href="/ch/10">Next</a></body></html>"#.to_owned(),
            captured_xhr: Vec::new(),
            canvas_pages_streamed: self.page_count,
            partial: false,
            canvas_selector_detected: Some("canvas.reader-page".to_owned()),
            captured_image_urls: Vec::new(),
            layout_dom_images: Vec::new(),
            harvested_user_agent: None,
            access_gate_detected: None,
        })
    }

    async fn open_interactive(
        &self,
        _url: &Url,
        _mode: InteractiveSessionMode,
        _http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        Ok(())
    }
}

#[derive(Debug)]
struct MockPostXhrTier3Backend {
    xhr_url: String,
    xhr_body: String,
}

#[async_trait]
impl Tier3BrowserBackend for MockPostXhrTier3Backend {
    fn is_available(&self) -> bool {
        true
    }

    async fn extract(
        &self,
        req: Tier3Request,
        _http: &HttpClient,
        _sink: Arc<dyn Tier3PageSink>,
        _cancel: CancellationToken,
    ) -> Result<Tier3Output, ScrapeError> {
        Ok(Tier3Output {
            final_url: req.url,
            rendered_html: "<html><body><div id='root'></div></body></html>".to_owned(),
            captured_xhr: vec![CapturedXhrJson {
                url: Url::parse(&self.xhr_url).expect("valid mock post xhr url"),
                method: "POST".to_owned(),
                status: 200,
                headers: BTreeMap::new(),
                body: self.xhr_body.clone(),
            }],
            canvas_pages_streamed: 0,
            partial: false,
            canvas_selector_detected: None,
            captured_image_urls: Vec::new(),
            layout_dom_images: Vec::new(),
            harvested_user_agent: None,
            access_gate_detected: None,
        })
    }

    async fn open_interactive(
        &self,
        _url: &Url,
        _mode: InteractiveSessionMode,
        _http: &HttpClient,
    ) -> Result<(), ScrapeError> {
        Ok(())
    }
}

#[tokio::test]
async fn tier0_detail_api_skips_chapter_urls_learns_chapter_link_and_preserves_canvas_strategy() {
    let chapter_html = r#"<!doctype html><html><head><title>Hero Chapter 5</title></head><body>
      <main class="reader-body">
        <img src="https://cdn.example/h/5/01.webp" />
        <img src="https://cdn.example/h/5/02.webp" />
        <img src="https://cdn.example/h/5/03.webp" />
      </main>
    </body></html>"#;

    let detail_html = r#"<!doctype html><html><head><title>Hero Saga</title></head><body>
      <h1>Hero Saga</h1>
      <div class="chapter-list">
        <a href="/manga/hero-saga/chapter-3">Chapter 3</a>
        <a href="/manga/hero-saga/chapter-2">Chapter 2</a>
        <a href="/manga/hero-saga/chapter-1">Chapter 1</a>
      </div>
    </body></html>"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "mixed.example/manga/hero-saga/chapter-5",
            "200 OK",
            "text/html; charset=utf-8",
            chapter_html,
            Vec::new(),
        ),
        (
            "mixed.example/manga/hero-saga",
            "200 OK",
            "text/html; charset=utf-8",
            detail_html,
            Vec::new(),
        ),
        (
            "canvas-keep.example/manga/sky",
            "200 OK",
            "text/html; charset=utf-8",
            detail_html,
            Vec::new(),
        ),
    ])
    .await;

    let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let mut seeded = SiteProfile::new("mixed.example", current_profile_ts());
    seeded.strategy = ProfileStrategy::Api;
    seeded.api_template = Some(mangacore::LearnedApiTemplates {
        detail: Some(mangacore::ApiEndpointTemplate {
            method: "GET".to_owned(),
            url_template: "http://mixed.example/api/broken-if-called/{id}".to_owned(),
            url_param_regex: Some("^/manga/(?P<id>[^/?#]+)".to_owned()),
            ..mangacore::ApiEndpointTemplate::default()
        }),
        chapter_pages: None,
    });
    profiles.upsert(&seeded).await.expect("seed mixed profile");

    let mut canvas_prof = SiteProfile::new("canvas-keep.example", current_profile_ts());
    canvas_prof.strategy = ProfileStrategy::Tier3Canvas;
    canvas_prof.confidence = 0.92;
    profiles
        .upsert(&canvas_prof)
        .await
        .expect("seed canvas profile");

    let registry =
        Registry::with_adaptive(client, Arc::clone(&profiles), Arc::new(NoopTier3Backend));

    let res_ch = registry
        .resolve(
            "http://mixed.example/manga/hero-saga/chapter-5",
            HeadlessPolicy::Disabled,
        )
        .await
        .expect("chapter URL must bypass detail api_template and resolve as chapter");
    assert!(
        matches!(res_ch, Resolved::Chapter { .. }),
        "chapter URL must resolve to Resolved::Chapter, got {res_ch:?}"
    );

    let res_detail = registry
        .resolve(
            "http://canvas-keep.example/manga/sky",
            HeadlessPolicy::Disabled,
        )
        .await
        .expect("detail page on canvas host must resolve");
    assert!(
        matches!(res_detail, Resolved::Manga(_)),
        "detail page must resolve as Manga"
    );
    let kept = profiles
        .get_by_host("canvas-keep.example")
        .await
        .expect("lookup")
        .expect("profile exists");
    assert_eq!(
        kept.strategy,
        ProfileStrategy::Tier3Canvas,
        "HTML detail resolve must not downgrade learned Tier3Canvas chapter strategy"
    );
    assert!(
        kept.selectors.chapter_link.is_some(),
        "Tier 2 detail extraction must learn chapter_link selector for Tier 0 replay"
    );

    server.abort();
}

#[tokio::test]
async fn cold_mirror_inherits_donor_api_template_on_first_visit_without_tier3() {
    // Non-trivial shell (>= 5 structural nodes) so DOM skeleton hash is eligible for mirror match.
    let shell_html = r#"<!doctype html><html><head><title>SPA</title></head><body>
      <header><nav><a href="/">Home</a><a href="/list">List</a></nav></header>
      <main id="app-shell"><section class="reader-host"></section></main>
      <footer><span>Footer</span></footer>
      <script src="/bundle.js"></script>
    </body></html>"#;
    let api_ch_1 = r#"{"data":{"pages":[{"url":"https://cdn.example/m1/01.webp"},{"url":"https://cdn.example/m1/02.webp"}]}}"#;
    let api_ch_2 = r#"{"data":{"pages":[{"url":"https://cdn.example/m2/01.webp"},{"url":"https://cdn.example/m2/02.webp"},{"url":"https://cdn.example/m2/03.webp"}]}}"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "api.spa-mirror.example/v1/chapters/ch-202",
            "200 OK",
            "application/json",
            api_ch_2,
            Vec::new(),
        ),
        (
            "spa-origin.example/manga/series-a/ch-101",
            "200 OK",
            "text/html; charset=utf-8",
            shell_html,
            Vec::new(),
        ),
        (
            "spa-mirror.example/manga/series-b/ch-202",
            "200 OK",
            "text/html; charset=utf-8",
            shell_html,
            Vec::new(),
        ),
    ])
    .await;

    let tier3_calls = Arc::new(AtomicUsize::new(0));
    let tier3 = Arc::new(MockXhrTier3Backend {
        calls: Arc::clone(&tier3_calls),
        xhr_url: "http://api.spa-origin.example/v1/chapters/ch-101".to_owned(),
        xhr_body: api_ch_1.to_owned(),
    });
    let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let registry = Registry::with_adaptive(client, Arc::clone(&profiles), tier3);

    let origin_url =
        Url::parse("http://spa-origin.example/manga/series-a/ch-101").expect("valid origin url");
    let ch1 = registry
        .chapter(&origin_url, HeadlessPolicy::Enabled)
        .await
        .expect("origin chapter must learn via Tier 3");
    assert_eq!(ch1.images.len(), 2, "origin chapter must return 2 pages");
    assert_eq!(
        tier3_calls.load(Ordering::Relaxed),
        1,
        "origin host must invoke Tier 3 once"
    );

    // Cold mirror on a DIFFERENT series slug: must inherit donor api_template, rewrite subdomain
    // api.spa-origin.example -> api.spa-mirror.example, and finish in pure HTTP with ZERO Tier 3 calls!
    let mirror_url =
        Url::parse("http://spa-mirror.example/manga/series-b/ch-202").expect("valid mirror url");
    let ch2 = registry
        .chapter(&mirror_url, HeadlessPolicy::Enabled)
        .await
        .expect("cold mirror must inherit api_template and run pure HTTP on first visit");
    assert_eq!(
        ch2.images.len(),
        3,
        "mirror chapter must return 3 API pages"
    );
    assert_eq!(
        tier3_calls.load(Ordering::Relaxed),
        1,
        "cold mirror must NOT invoke Tier 3 when donor skeleton + api_template match"
    );

    server.abort();
}

#[tokio::test]
async fn canvas_redirect_keys_cache_uris_off_submitted_url_and_post_xhr_still_returns_pages() {
    let canvas_html = r#"<!doctype html><html><head><title>Canvas</title></head><body>
      <canvas class="reader-page" width="800" height="1200"></canvas>
      <script>ctx.drawImage(img,0,0,100,100,0,0,100,100);</script>
    </body></html>"#;
    let spa_html = r#"<!doctype html><html><body><div id="__next"></div><script src="/a.js"></script></body></html>"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "redir-canvas.example/ch/9",
            "200 OK",
            "text/html; charset=utf-8",
            canvas_html,
            Vec::new(),
        ),
        (
            "post-xhr.example/read/opaque",
            "200 OK",
            "text/html; charset=utf-8",
            spa_html,
            Vec::new(),
        ),
    ])
    .await;

    // 1. Canvas redirect must keep cache URIs keyed off pre-redirect submitted URL.
    let submitted = Url::parse("http://redir-canvas.example/ch/9").expect("submitted url");
    let redirected =
        Url::parse("http://redir-canvas.example/viewer/9-final").expect("redirected url");
    let profiles1: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let reg1 = Registry::with_adaptive(
        client.clone(),
        profiles1,
        Arc::new(RedirectingCanvasTier3Backend {
            redirect_to: redirected,
            page_count: 2,
        }),
    );
    let (ch, _) = reg1
        .chapter_with_stream(
            &submitted,
            HeadlessPolicy::Enabled,
            RequestPriority::Foreground,
            Some(CancellationToken::new()),
            Arc::new(NullPageSink),
        )
        .await
        .expect("redirected canvas chapter must succeed");
    assert_eq!(
        ch.images[0].url.as_str(),
        canvas_page_cache_uri(&submitted, 0),
        "canvas cache URI must use pre-redirect submitted URL so ImageCachePageSink keys match"
    );
    assert!(
        ch.next.is_some(),
        "canvas chapter rendered_html snapshot must preserve next navigation link"
    );

    // 2. Non-parameterizable POST XHR JSON must still return extracted pages.
    let profiles2: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let reg2 = Registry::with_adaptive(
        client,
        Arc::clone(&profiles2),
        Arc::new(MockPostXhrTier3Backend {
            xhr_url: "http://post-xhr.example/graphql".to_owned(),
            xhr_body: r#"{"data":{"pages":["https://cdn.example/g/1.webp","https://cdn.example/g/2.webp"]}}"#.to_owned(),
        }),
    );
    let post_url = Url::parse("http://post-xhr.example/read/opaque").expect("post url");
    let post_ch = reg2
        .chapter(&post_url, HeadlessPolicy::Enabled)
        .await
        .expect("non-parameterizable POST XHR must still return extracted pages");
    assert_eq!(
        post_ch.images.len(),
        2,
        "must return both pages from POST XHR JSON"
    );
    let prof2 = profiles2
        .get_by_host("post-xhr.example")
        .await
        .expect("lookup")
        .expect("profile persisted");
    assert_ne!(
        prof2.strategy,
        ProfileStrategy::Api,
        "non-parameterizable POST XHR must not falsely set strategy to Api"
    );

    server.abort();
}
