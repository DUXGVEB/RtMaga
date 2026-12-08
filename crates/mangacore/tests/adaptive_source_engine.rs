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

#[derive(Debug)]
struct MockChapterAndDropdownTier3Backend {
    dropdown_xhr_url: String,
    dropdown_xhr_body: String,
    pages_xhr_url: String,
    pages_xhr_body: String,
    rendered_html: String,
}

#[async_trait]
impl Tier3BrowserBackend for MockChapterAndDropdownTier3Backend {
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
            rendered_html: self.rendered_html.clone(),
            captured_xhr: vec![
                CapturedXhrJson {
                    url: Url::parse(&self.dropdown_xhr_url).expect("dropdown xhr url"),
                    method: "GET".to_owned(),
                    status: 200,
                    headers: BTreeMap::new(),
                    body: self.dropdown_xhr_body.clone(),
                },
                CapturedXhrJson {
                    url: Url::parse(&self.pages_xhr_url).expect("pages xhr url"),
                    method: "GET".to_owned(),
                    status: 200,
                    headers: BTreeMap::new(),
                    body: self.pages_xhr_body.clone(),
                },
            ],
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
struct MockHtmlTier3Backend {
    calls: Arc<AtomicUsize>,
    rendered_html: String,
}

#[async_trait]
impl Tier3BrowserBackend for MockHtmlTier3Backend {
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
            rendered_html: self.rendered_html.clone(),
            captured_xhr: Vec::new(),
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
#[expect(
    clippy::too_many_lines,
    reason = "covers warm Tier 0 page_kind guard, Tier 3 chapter XHR isolation, L5 resolve, parent fallback metadata, WAF 403 escalation, and cancellation"
)]
async fn url_adaptation_guards_tier0_tier3_xhr_extended_layers_stale_and_403_escalation() {
    // 1. Catalog homepage containing latest-chapter `.ch-link` elements inside cards.
    let home_catalog_html = r#"<!doctype html><html><head><title>Hub Example</title></head><body>
      <main class="grid">
        <div class="card"><a href="/manga/alpha"><img src="https://cdn.example/c1.jpg" alt="Alpha" /></a><a class="ch-link" href="/manga/alpha/chapter-10">Chapter 10</a></div>
        <div class="card"><a href="/manga/beta"><img src="https://cdn.example/c2.jpg" alt="Beta" /></a><a class="ch-link" href="/manga/beta/chapter-20">Chapter 20</a></div>
        <div class="card"><a href="/manga/gamma"><img src="https://cdn.example/c3.jpg" alt="Gamma" /></a><a class="ch-link" href="/manga/gamma/chapter-30">Chapter 30</a></div>
        <div class="card"><a href="/manga/delta"><img src="https://cdn.example/c4.jpg" alt="Delta" /></a><a class="ch-link" href="/manga/delta/chapter-40">Chapter 40</a></div>
      </main>
    </body></html>"#;

    // 2. Direct chapter page with chapter-selector dropdown links matching `.ch-link` and parent link.
    let chapter_with_dropdown_html = r#"<!doctype html><html><head><title>Chapter 5</title></head><body>
      <nav class="breadcrumb"><a href="/manga/alpha">Alpha Series</a></nav>
      <div class="dropdown">
        <a class="ch-link" href="/manga/alpha/chapter-4">Chapter 4</a>
        <a class="ch-link" href="/manga/alpha/chapter-5">Chapter 5</a>
        <a class="ch-link" href="/manga/alpha/chapter-6">Chapter 6</a>
      </div>
      <main class="reading-content">
        <img src="https://cdn.example/a/5/01.webp" />
        <img src="https://cdn.example/a/5/02.webp" />
        <img src="https://cdn.example/a/5/03.webp" />
      </main>
    </body></html>"#;

    // Parent page with title & cover but no static chapter list (tests parent fallback metadata preservation).
    let parent_no_chapters_html = r#"<!doctype html><html><head>
      <title>Alpha Real Title</title>
      <meta property="og:image" content="https://cdn.example/alpha-cover.webp" />
    </head><body><h1>Alpha Real Title</h1><p>Synopsis text.</p></body></html>"#;

    // 3. Non-comic article page on the same warm host (must NOT mark host profile stale).
    let non_comic_html = "<!doctype html><html><head><title>Privacy Policy</title></head><body>
      <article>
        <p>This privacy policy explains how our website collects standard server logs and handles inquiries from visitors worldwide over long periods of operation.</p>
        <p>We do not sell personal data to third parties and you may contact our support desk at any time to request deletion of submitted correspondence or cookies.</p>
        <p>Additional legal disclosures, regional compliance notices, and administrative contact information remain published on this documentation page for reference.</p>
      </article>
    </body></html>";

    // 4. Direct chapter URL whose images are encoded in an L5 `atob(...)` JS payload (no static <img>).
    // Base64 of `["https://cdn.example/l5/1.webp","https://cdn.example/l5/2.webp","https://cdn.example/l5/3.webp"]`
    let l5_chapter_html = r#"<!doctype html><html><head><title>Encoded Chapter 7</title></head><body>
      <div class="reader-shell"></div>
      <script>
        var pages = JSON.parse(atob("WyJodHRwczovL2Nkbi5leGFtcGxlL2w1LzEud2VicCIsImh0dHBzOi8vY2RuLmV4YW1wbGUvbDUvMi53ZWJwIiwiaHR0cHM6Ly9jZG4uZXhhbXBsZS9sNS8zLndlYnAiXQ=="));
      </script>
    </body></html>"#;

    // 5. Empty SPA shell for Tier 3 chapter XHR isolation test.
    let spa_chapter_shell = r#"<!doctype html><html><body><div id="app"></div><script src="/bundle.js"></script></body></html>"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "warm.example/manga/alpha/chapter-5",
            "200 OK",
            "text/html; charset=utf-8",
            chapter_with_dropdown_html,
            Vec::new(),
        ),
        (
            "warm.example/manga/alpha",
            "200 OK",
            "text/html; charset=utf-8",
            parent_no_chapters_html,
            Vec::new(),
        ),
        (
            "warm.example/privacy",
            "200 OK",
            "text/html; charset=utf-8",
            non_comic_html,
            Vec::new(),
        ),
        (
            "warm.example/ ",
            "200 OK",
            "text/html; charset=utf-8",
            home_catalog_html,
            Vec::new(),
        ),
        (
            "l5-direct.example/manga/demo/chapter-7",
            "200 OK",
            "text/html; charset=utf-8",
            l5_chapter_html,
            Vec::new(),
        ),
        (
            "xhr-ch.example/manga/star/chapter-99",
            "200 OK",
            "text/html; charset=utf-8",
            spa_chapter_shell,
            Vec::new(),
        ),
        (
            "waf403.example/manga/shielded",
            "403 Forbidden",
            "text/plain",
            "Forbidden",
            Vec::new(),
        ),
    ])
    .await;

    // Seed a warm profile with `.ch-link` selector on `warm.example`.
    let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let mut warm_prof = SiteProfile::new("warm.example", current_profile_ts());
    warm_prof.strategy = ProfileStrategy::Html;
    warm_prof.selectors.chapter_link = Some(".ch-link".to_owned());
    warm_prof.confidence = 0.90;
    profiles
        .upsert(&warm_prof)
        .await
        .expect("seed warm profile");

    let registry = Registry::with_adaptive(
        client.clone(),
        Arc::clone(&profiles),
        Arc::new(NoopTier3Backend),
    );

    // Bug 10a: Homepage catalog must resolve as Catalog, NOT Manga from `.ch-link` card links.
    let res_home = registry
        .resolve("http://warm.example/", HeadlessPolicy::Disabled)
        .await
        .expect("homepage must resolve as catalog");
    assert!(
        matches!(res_home, Resolved::Catalog(_)),
        "warm chapter_link selector must not misclassify homepage catalog as Manga, got {res_home:?}"
    );

    // Bug 10b + Bug 14: Direct chapter URL must resolve as Chapter (not Manga from dropdown `.ch-link`)
    // and preserve parent title/cover even when parent lacks a static chapter list.
    let res_ch = registry
        .resolve(
            "http://warm.example/manga/alpha/chapter-5",
            HeadlessPolicy::Disabled,
        )
        .await
        .expect("chapter with dropdown must resolve as Chapter");
    match res_ch {
        Resolved::Chapter { manga, at } => {
            assert_eq!(
                manga.title, "Alpha Real Title",
                "parent fallback must preserve real series title from parent page"
            );
            assert_eq!(
                manga.cover.as_ref().map(Url::as_str),
                Some("https://cdn.example/alpha-cover.webp"),
                "parent fallback must preserve real cover URL from parent page"
            );
            assert!(at.url.as_str().ends_with("/chapter-5"));
        }
        other => panic!("expected Resolved::Chapter, got {other:?}"),
    }

    // Bug 13b: Non-comic page on the warm host must NOT mark the healthy host profile stale.
    let _ = registry
        .resolve("http://warm.example/privacy", HeadlessPolicy::Disabled)
        .await
        .expect_err("privacy article must fail as non-comic");
    let after_non_comic = profiles
        .get_by_host("warm.example")
        .await
        .expect("lookup")
        .expect("profile must still exist");
    assert!(
        !after_non_comic.stale,
        "NotAComicPage must never mark a working host SiteProfile stale"
    );

    // Bug 12: Direct chapter URL resolved via `resolve_with_diagnostics_full` must execute L5
    // extended HTTP layer without Tier 3.
    let l5_out = registry
        .resolve_with_diagnostics_full(
            "http://l5-direct.example/manga/demo/chapter-7",
            HeadlessPolicy::Disabled,
            RequestPriority::Foreground,
        )
        .await
        .expect("direct chapter resolve must run extended L2-L7 HTTP layers");
    assert!(matches!(l5_out.resolved, Resolved::Chapter { .. }));
    assert_eq!(
        l5_out.parsed_chapter.as_ref().map(|c| c.images.len()),
        Some(3),
        "L5 direct chapter resolve must pre-populate 3 chapter pages"
    );

    // Bug 11: Tier 3 resolve on a Chapter URL with both chapter-dropdown XHR and chapter-pages XHR
    // must resolve as Chapter and learn `api_template.chapter_pages` without poisoning `detail`.
    let profiles_xhr: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let xhr_backend = Arc::new(MockChapterAndDropdownTier3Backend {
        dropdown_xhr_url: "http://xhr-ch.example/api/series/star/chapters".to_owned(),
        dropdown_xhr_body: r#"{"title":"Star","chapters":[{"url":"/manga/star/chapter-98","name":"Chapter 98"},{"url":"/manga/star/chapter-99","name":"Chapter 99"}]}"#.to_owned(),
        pages_xhr_url: "http://xhr-ch.example/api/chapters/chapter-99/pages".to_owned(),
        pages_xhr_body: r#"{"pages":["https://cdn.example/s/99/1.webp","https://cdn.example/s/99/2.webp"]}"#.to_owned(),
        rendered_html: "<html><body><div id='app'></div></body></html>".to_owned(),
    });
    let reg_xhr = Registry::with_adaptive(client.clone(), Arc::clone(&profiles_xhr), xhr_backend);
    let xhr_out = reg_xhr
        .resolve_with_diagnostics_full(
            "http://xhr-ch.example/manga/star/chapter-99",
            HeadlessPolicy::Enabled,
            RequestPriority::Foreground,
        )
        .await
        .expect("Tier 3 chapter XHR resolve must succeed");
    assert!(
        matches!(xhr_out.resolved, Resolved::Chapter { .. }),
        "chapter URL must resolve as Chapter even when dropdown XHR is present, got {:?}",
        xhr_out.resolved
    );
    let learned_xhr = profiles_xhr
        .get_by_host("xhr-ch.example")
        .await
        .expect("lookup")
        .expect("profile learned");
    assert!(
        learned_xhr
            .api_template
            .as_ref()
            .and_then(|a| a.chapter_pages.as_ref())
            .is_some(),
        "chapter pages XHR must populate api_template.chapter_pages"
    );
    assert!(
        learned_xhr
            .api_template
            .as_ref()
            .and_then(|a| a.detail.as_ref())
            .is_none(),
        "chapter URL must NOT poison api_template.detail"
    );

    // Bug 15: Plain HTTP 403 WAF block must escalate to Tier 3 WebView when enabled.
    let waf_calls = Arc::new(AtomicUsize::new(0));
    let waf_backend = Arc::new(MockHtmlTier3Backend {
        calls: Arc::clone(&waf_calls),
        rendered_html: r#"<!doctype html><html><head><title>Shielded Hero</title></head><body>
          <h1>Shielded Hero</h1>
          <div class="chapters">
            <a href="/manga/shielded/chapter-1">Chapter 1</a>
            <a href="/manga/shielded/chapter-2">Chapter 2</a>
          </div>
        </body></html>"#
            .to_owned(),
    });
    let reg_waf = Registry::with_adaptive(
        client.clone(),
        Arc::new(InMemoryProfileStore::new()),
        waf_backend,
    );
    let waf_res = reg_waf
        .resolve(
            "http://waf403.example/manga/shielded",
            HeadlessPolicy::Enabled,
        )
        .await
        .expect("HTTP 403 WAF block must escalate to Tier 3 WebView");
    assert!(matches!(waf_res, Resolved::Manga(_)));
    assert_eq!(waf_calls.load(Ordering::Relaxed), 1);

    // Bug 3: Pre-cancelled CancellationToken must abort resolve_with_diagnostics_full_and_cancel immediately.
    let cancel_tok = CancellationToken::new();
    cancel_tok.cancel();
    let cancel_err = registry
        .resolve_with_diagnostics_full_and_cancel(
            "http://warm.example/",
            HeadlessPolicy::Disabled,
            RequestPriority::Foreground,
            Some(cancel_tok),
        )
        .await
        .expect_err("cancelled token must fail with ScrapeError::Cancelled");
    assert!(
        matches!(cancel_err.0, ScrapeError::Cancelled),
        "expected ScrapeError::Cancelled, got {:?}",
        cancel_err.0
    );

    server.abort();
}

#[derive(Debug)]
struct MockScrambledXhrAndCanvasBackend {
    xhr_entries: Vec<CapturedXhrJson>,
    canvas_pages: usize,
    rendered_html: String,
    user_agent: String,
}

#[async_trait]
impl Tier3BrowserBackend for MockScrambledXhrAndCanvasBackend {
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
        for idx in 0..self.canvas_pages {
            sink.on_canvas_page(StreamedCanvasPage {
                page_index: idx,
                total_hint: Some(self.canvas_pages),
                webp_bytes: Bytes::from_static(b"RIFF\x10\x00\x00\x00WEBPVP8 \x04\x00\x00\x00fake"),
                mime_type: "image/webp".to_owned(),
                capture_kind: mangacore::PageCaptureKind::CanvasWebp,
            })
            .await?;
        }
        Ok(Tier3Output {
            final_url: req.url,
            rendered_html: self.rendered_html.clone(),
            captured_xhr: self.xhr_entries.clone(),
            canvas_pages_streamed: self.canvas_pages,
            partial: false,
            canvas_selector_detected: Some("canvas.viewer-canvas".to_owned()),
            captured_image_urls: Vec::new(),
            layout_dom_images: Vec::new(),
            harvested_user_agent: Some(self.user_agent.clone()),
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
#[expect(
    clippy::too_many_lines,
    reason = "verifies end-to-end story viewer JSON link filtering, canvas preference over scrambled XHR, title extraction, and CDN header isolation"
)]
async fn direct_story_viewer_resolve_streams_canvas_over_scrambled_xhr_and_isolates_api_headers() {
    let spa_shell = r#"<!doctype html>
    <html><head><title>Episode 14: Dawn</title></head><body>
      <div id="__next"></div>
      <script src="/bundle.js"></script>
    </body></html>"#;

    let (client, server, _hits) = spawn_mock_http_proxy(vec![
        (
            "story-viewer.example/viewer/stories/250568",
            "200 OK",
            "text/html; charset=utf-8",
            spa_shell,
            Vec::new(),
        ),
        (
            "plain-viewer.example/viewer/stories/300100",
            "200 OK",
            "text/html; charset=utf-8",
            spa_shell,
            Vec::new(),
        ),
    ])
    .await;

    let mut api_headers = BTreeMap::new();
    api_headers.insert("Accept".to_owned(), "application/json".to_owned());
    api_headers.insert("Content-Type".to_owned(), "application/json".to_owned());
    api_headers.insert("X-Requested-With".to_owned(), "storyviewer".to_owned());
    api_headers.insert("X-Client-Hash".to_owned(), "abcdef012345".to_owned());

    // XHR 1: larger 4-item metadata array of non-image story/work HTML routes (must be ignored).
    let related_xhr = CapturedXhrJson {
        url: Url::parse("http://story-viewer.example/api/v1/recommendations").expect("url"),
        method: "GET".to_owned(),
        status: 200,
        headers: api_headers.clone(),
        body: r#"{"data":{"featured":[
            {"url":"http://story-viewer.example/viewer/stories/101","title":"S1"},
            {"url":"http://story-viewer.example/viewer/stories/102","title":"S2"},
            {"url":"http://story-viewer.example/works/201","title":"W1"},
            {"url":"http://story-viewer.example/entry/301","title":"E1"}
        ]}}"#
            .to_owned(),
    };

    // XHR 2: client-scrambled tile grid payload (`gridshuffle` + `gridsize` + `key`).
    let scrambled_read_xhr = CapturedXhrJson {
        url: Url::parse("http://story-viewer.example/api/app/episodes/250568/read_v4")
            .expect("url"),
        method: "GET".to_owned(),
        status: 200,
        headers: api_headers.clone(),
        body: r#"{"data":{"reading_episode":{
            "title":"Episode 14: Dawn",
            "pages":[
                {"url":"https://cdn.story-media.example/c!/q=90,f=webp:jpeg/gridshuffle32:32/images/page/01.jpg","gridsize":32,"key":"k1","width":800,"height":1136},
                {"url":"https://cdn.story-media.example/c!/q=90,f=webp:jpeg/gridshuffle32:32/images/page/02.jpg","gridsize":32,"key":"k2","width":800,"height":1136}
            ]
        }}}"#
        .to_owned(),
    };

    let profiles_canvas: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let backend_canvas = Arc::new(MockScrambledXhrAndCanvasBackend {
        xhr_entries: vec![related_xhr.clone(), scrambled_read_xhr],
        canvas_pages: 2,
        rendered_html: r#"<!doctype html><html><head><title>Fallback Doc Title</title></head><body><a href="/works/99">Series</a></body></html>"#.to_owned(),
        user_agent: "AndroidWebView/131.0".to_owned(),
    });
    let reg_canvas =
        Registry::with_adaptive(client.clone(), Arc::clone(&profiles_canvas), backend_canvas);

    let sink = Arc::new(RecordingPageSink::default());
    let sink_cloned = Arc::clone(&sink);
    let sink_dyn: Arc<dyn Tier3PageSink> = sink_cloned;
    let out = reg_canvas
        .resolve_with_diagnostics_full_cancel_and_sink(
            "http://story-viewer.example/viewer/stories/250568",
            HeadlessPolicy::Enabled,
            RequestPriority::Foreground,
            Some(CancellationToken::new()),
            sink_dyn,
        )
        .await
        .expect("direct story viewer link must resolve cleanly");

    assert_eq!(
        *sink.pages.lock().await,
        vec![0, 1],
        "resolve sink must receive streamed canvas pages"
    );
    let parsed_ch = out.parsed_chapter.expect("pre-parsed chapter returned");
    assert_eq!(
        parsed_ch.name, "Episode 14: Dawn",
        "episode title from JSON must be used instead of generic 'Chapter'"
    );
    assert!(
        parsed_ch
            .images
            .iter()
            .all(|img| img.url.as_str().starts_with(CANVAS_CACHE_SCHEME_PREFIX)),
        "streamed canvas URIs must win over raw scrambled tile URLs"
    );

    let saved_canvas_prof = profiles_canvas
        .get_by_host("story-viewer.example")
        .await
        .expect("lookup")
        .expect("profile persisted");
    assert_eq!(saved_canvas_prof.strategy, ProfileStrategy::Tier3Canvas);
    assert!(
        saved_canvas_prof.api_template.is_none(),
        "scrambled tile API must never be saved as a pure-HTTP Tier 0 api_template"
    );
    assert_eq!(
        saved_canvas_prof
            .headers
            .get("User-Agent")
            .map(String::as_str),
        Some("AndroidWebView/131.0"),
        "harvested WebView User-Agent must be saved on learned profile"
    );

    // Case 2: Unscrambled XHR chapter on cross-domain CDN must isolate RPC headers while keeping UA.
    let unscrambled_xhr = CapturedXhrJson {
        url: Url::parse("http://plain-viewer.example/api/app/episodes/300100/read").expect("url"),
        method: "GET".to_owned(),
        status: 200,
        headers: api_headers,
        body: r#"{"data":{"reading_episode":{
            "title":"Episode 1: Start",
            "pages":[
                {"url":"https://cdn.plain-media.example/c!/q=90,f=webp:jpeg/images/page/01.jpg"},
                {"url":"https://cdn.plain-media.example/c!/q=90,f=webp:jpeg/images/page/02.jpg"}
            ]
        }}}"#
            .to_owned(),
    };
    let profiles_plain: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
    let backend_plain = Arc::new(MockScrambledXhrAndCanvasBackend {
        xhr_entries: vec![related_xhr, unscrambled_xhr],
        canvas_pages: 0,
        rendered_html: String::new(),
        user_agent: "AndroidWebView/131.0".to_owned(),
    });
    let reg_plain =
        Registry::with_adaptive(client.clone(), Arc::clone(&profiles_plain), backend_plain);
    let plain_out = reg_plain
        .resolve_with_diagnostics_full(
            "http://plain-viewer.example/viewer/stories/300100",
            HeadlessPolicy::Enabled,
            RequestPriority::Foreground,
        )
        .await
        .expect("unscrambled XHR story link must resolve");
    let plain_ch = plain_out.parsed_chapter.expect("parsed chapter");
    assert_eq!(plain_ch.name, "Episode 1: Start");
    assert_eq!(plain_ch.images.len(), 2);
    for img in &plain_ch.images {
        assert_eq!(
            img.headers.get("User-Agent").map(String::as_str),
            Some("AndroidWebView/131.0"),
            "harvested WebView User-Agent must be attached to CDN PageImage"
        );
        assert!(
            !img.headers.contains_key("Accept")
                && !img.headers.contains_key("Content-Type")
                && !img.headers.contains_key("X-Requested-With")
                && !img.headers.contains_key("X-Client-Hash"),
            "API-only headers must not pollute cross-domain CDN PageImage: {:?}",
            img.headers
        );
    }

    server.abort();
}
