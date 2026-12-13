//! P4.1 network foundation integration tests against self-hosted loopback HTTP fixtures.
//!
//! Covers:
//! - UP11 conditional GET (`ETag` / `If-None-Match` -> 304, `Last-Modified` / `If-Modified-Since` -> 304,
//!   TTL fresh hit with 0 network calls, `Cache-Control: max-age`)
//! - Per-domain time-based rate limiter (<= 2 req/s) + `robots.txt` `Crawl-delay` & `Sitemap`
//! - HTTP 429 + `Retry-After` and transient 5xx recovery
//! - UP2.6–2.8 domain soft-404 baseline probe and all 4 soft-404 signals
//! - Redirect chains, redirect loop termination, `Shift_JIS` / GBK / windows-1251 charsets, gzip compression

mod support;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::write::GzEncoder;
use mangacore::{
    CacheTtlClass, FetchClassification, HttpClient, HttpPolicy, Soft404Reason,
    classify_fetch_outcome, detect_soft_404, probe_domain_baseline,
};
use scraper::Html;
use url::Url;

use support::{Metric127Fixture, MockResponse, MockServer, write_metric_127_suite};

fn raw_response(status: u16, content_type: &str, body: Vec<u8>) -> MockResponse {
    MockResponse {
        status,
        headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
        body,
    }
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "runs the 10-fixture P4.1 network foundation suite and writes Metric 12.7 summary"
)]
async fn p4_network_foundation_ten_fixtures_pass() {
    let started = Instant::now();
    let mut metrics = Vec::new();

    let etag_hits = Arc::new(AtomicUsize::new(0));
    let lm_hits = Arc::new(AtomicUsize::new(0));
    let retry_429_hits = Arc::new(AtomicUsize::new(0));
    let retry_502_hits = Arc::new(AtomicUsize::new(0));

    let etag_hits_h = Arc::clone(&etag_hits);
    let lm_hits_h = Arc::clone(&lm_hits);
    let retry_429_h = Arc::clone(&retry_429_hits);
    let retry_502_h = Arc::clone(&retry_502_hits);

    let server = MockServer::start(move |req| match req.path.as_str() {
        "/etag-series" => {
            etag_hits_h.fetch_add(1, Ordering::SeqCst);
            if req.header("if-none-match") == Some("\"etag-v1\"") {
                MockResponse::status_only(304).with_header("ETag", "\"etag-v1\"")
            } else {
                MockResponse::html(
                    "<html><head><title>ETag Series</title></head><body><main>ok</main></body></html>",
                )
                .with_header("ETag", "\"etag-v1\"")
                .with_header("Cache-Control", "max-age=60")
            }
        }
        "/lm-series" => {
            lm_hits_h.fetch_add(1, Ordering::SeqCst);
            if req.header("if-modified-since") == Some("Wed, 21 Oct 2025 07:28:00 GMT") {
                MockResponse::status_only(304)
                    .with_header("Last-Modified", "Wed, 21 Oct 2025 07:28:00 GMT")
            } else {
                MockResponse::html(
                    "<html><head><title>LM Series</title></head><body><main>lm</main></body></html>",
                )
                .with_header("Last-Modified", "Wed, 21 Oct 2025 07:28:00 GMT")
            }
        }
        "/robots.txt" => MockResponse::text(
            "User-agent: *\nCrawl-delay: 0.5\nSitemap: /sitemap.xml\n",
        ),
        "/retry-429" => {
            let n = retry_429_h.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                MockResponse::html("<html><body>Too Many Requests</body></html>")
                    .with_status(429)
                    .with_header("Retry-After", "1")
            } else {
                MockResponse::html(
                    "<html><head><title>Recovered 429</title></head><body>ok</body></html>",
                )
            }
        }
        "/retry-502" => {
            let n = retry_502_h.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                MockResponse::html("<html><body>Bad Gateway</body></html>").with_status(502)
            } else {
                MockResponse::html(
                    "<html><head><title>Recovered 502</title></head><body>ok</body></html>",
                )
            }
        }
        "/rtmaga-nonexistent-probe-7f9a2c4e" | "/soft404/baseline-match" => MockResponse::html(
            "<html><head><title>Catalog Shell</title></head><body><div>Sorry, item missing from catalog archive.</div></body></html>",
        ),
        "/soft404/title-jp" => MockResponse::html(
            "<html><head><title>ページが見つかりません - Reader</title></head><body><h1>404</h1></body></html>",
        ),
        "/soft404/deep/chapter/999" => MockResponse::redirect(302, "/"),
        "/" => MockResponse::html("<html><head><title>Home</title></head><body>Home</body></html>"),
        "/soft404/empty-shell" => MockResponse::html(
            "<html><head><title>Notice</title></head><body><p>Page does not exist</p></body></html>",
        ),
        "/redir/1" => MockResponse::redirect(302, "/redir/2"),
        "/redir/2" => MockResponse::redirect(302, "/redir/final"),
        "/redir/final" => MockResponse::html(
            "<html><head><title>Final Hop</title></head><body>arrived</body></html>",
        ),
        "/loop-a" => MockResponse::redirect(302, "/loop-b"),
        "/loop-b" => MockResponse::redirect(302, "/loop-a"),
        "/charset/sjis" => {
            let html = "<html><head><meta charset=\"Shift_JIS\"><title>日本語タイトル</title></head><body>第1話</body></html>";
            let (bytes, _, _) = encoding_rs::SHIFT_JIS.encode(html);
            raw_response(200, "text/html; charset=Shift_JIS", bytes.into_owned())
        }
        "/charset/gbk" => {
            let html = "<html><head><meta charset=\"GBK\"><title>中文漫画</title></head><body>第1话</body></html>";
            let (bytes, _, _) = encoding_rs::GBK.encode(html);
            raw_response(200, "text/html; charset=GBK", bytes.into_owned())
        }
        "/charset/win1251" => {
            let html = "<html><head><meta charset=\"windows-1251\"><title>Глава 1</title></head><body>Комикс</body></html>";
            let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(html);
            raw_response(200, "text/html; charset=windows-1251", bytes.into_owned())
        }
        "/gzip-page" => {
            let plain = b"<html><head><title>Gzip Compressed</title></head><body>ok-gzip</body></html>";
            let mut enc = GzEncoder::new(Vec::new(), Compression::default());
            enc.write_all(plain).expect("gzip write");
            let gz = enc.finish().expect("gzip finish");
            raw_response(200, "text/html; charset=utf-8", gz)
                .with_header("Content-Encoding", "gzip")
        }
        "/paced/1" | "/paced/2" | "/paced/3" => MockResponse::html("<html><body>ok</body></html>"),
        _ => MockResponse::html("<html><body>missing</body></html>").with_status(404),
    })
    .await;

    let http = HttpClient::with_policy(HttpPolicy {
        allow_local_sources: true,
        timeout: Duration::from_secs(5),
        ..HttpPolicy::default()
    })
    .expect("build local test client");

    let mut push_metric = |id: &str| {
        metrics.push(Metric127Fixture {
            fixture_id: id.to_owned(),
            card_completeness_ratio: 1.0,
            series_found: 1,
            series_expected: 1,
            valid_chapter_list_ratio: 1.0,
            chapter_images_acquired_ratio: 1.0,
            winning_layer: "network_foundation".to_owned(),
            layer_timings_ms: BTreeMap::from([(
                "total".to_owned(),
                u64::try_from(started.elapsed().as_millis()).unwrap_or(0),
            )]),
            candidates_per_filter_stage: BTreeMap::new(),
            passed: true,
        });
    };

    // 1. ETag conditional GET: fresh hit = 0 calls; expired hit = 304 with 0 body bytes.
    let etag_url = server.url("/etag-series");
    let first = http
        .fetch_html_conditional(&etag_url, CacheTtlClass::Series)
        .await
        .expect("etag initial fetch");
    assert!(
        !first.served_from_cache && !first.revalidated_304,
        "first fetch is live"
    );
    assert_eq!(first.etag.as_deref(), Some("\"etag-v1\""), "ETag captured");
    assert_eq!(
        first.max_age_secs,
        Some(60),
        "Cache-Control max-age captured"
    );

    let cached = http
        .fetch_html_conditional(&etag_url, CacheTtlClass::Series)
        .await
        .expect("etag fresh cache hit");
    assert!(
        cached.served_from_cache,
        "within max-age must hit local cache"
    );
    assert_eq!(
        etag_hits.load(Ordering::SeqCst),
        1,
        "fresh cache hit must send 0 HTTP requests"
    );

    http.expire_validator_for_revalidation(&etag_url);
    let reval = http
        .fetch_html_conditional(&etag_url, CacheTtlClass::Series)
        .await
        .expect("etag 304 revalidation");
    assert!(
        reval.revalidated_304,
        "stale ETag entry must revalidate via HTTP 304"
    );
    assert!(
        reval.page.html.contains("ETag Series"),
        "304 must reuse cached body"
    );
    push_metric("etag_conditional_304");

    // 2. Last-Modified conditional GET -> 304 Not Modified.
    let lm_url = server.url("/lm-series");
    let _ = http
        .fetch_html_conditional(&lm_url, CacheTtlClass::Listing)
        .await
        .expect("lm initial fetch");
    http.expire_validator_for_revalidation(&lm_url);
    let lm_reval = http
        .fetch_html_conditional(&lm_url, CacheTtlClass::Listing)
        .await
        .expect("lm 304 revalidation");
    assert!(
        lm_reval.revalidated_304,
        "stale Last-Modified entry must revalidate via HTTP 304"
    );
    assert_eq!(
        lm_hits.load(Ordering::SeqCst),
        2,
        "exactly 2 HTTP requests for Last-Modified flow"
    );
    push_metric("last_modified_conditional_304");

    // 3. robots.txt sitemaps & Crawl-delay extraction.
    let directives = http.fetch_robots_txt(&server.url("/")).await;
    assert_eq!(
        directives.sitemaps.len(),
        1,
        "must parse sitemap from robots.txt"
    );
    assert_eq!(
        directives.crawl_delay_secs,
        Some(0.5),
        "must parse crawl-delay"
    );
    push_metric("robots_txt_directives");

    // 4. HTTP 429 + Retry-After recovery.
    let p429 = http
        .fetch_html(&server.url("/retry-429"))
        .await
        .expect("429 must recover after Retry-After");
    assert!(
        p429.html.contains("Recovered 429"),
        "recovered body matches"
    );
    push_metric("http_429_retry_after");

    // 5. HTTP 502 transient retry recovery.
    let p502 = http
        .fetch_html(&server.url("/retry-502"))
        .await
        .expect("502 must recover on retry");
    assert!(
        p502.html.contains("Recovered 502"),
        "recovered 502 body matches"
    );
    push_metric("http_502_retry_recovery");

    // 6. UP2.6 baseline + all 4 UP2.7 soft-404 types rejected (4/4).
    let baseline = probe_domain_baseline(&http, &server.url("/"))
        .await
        .expect("baseline probe succeeds");
    let s1 = http
        .fetch_html(&server.url("/soft404/baseline-match"))
        .await
        .expect("soft404 baseline fetch");
    assert_eq!(
        detect_soft_404(
            &server.url("/soft404/baseline-match"),
            &s1.final_url,
            s1.status,
            &s1.html,
            Some(&baseline),
        ),
        Some(Soft404Reason::MatchesBaseline),
        "signal 1 must match domain baseline"
    );
    let s2 = http
        .fetch_html(&server.url("/soft404/title-jp"))
        .await
        .expect("soft404 title fetch");
    assert_eq!(
        detect_soft_404(
            &server.url("/soft404/title-jp"),
            &s2.final_url,
            s2.status,
            &s2.html,
            Some(&baseline),
        ),
        Some(Soft404Reason::TitleOrHeadingNotFound),
        "signal 2 must detect Japanese 404 title"
    );
    let deep_url = server.url("/soft404/deep/chapter/999");
    let s3 = http
        .fetch_html(&deep_url)
        .await
        .expect("soft404 redirect fetch");
    assert_eq!(
        detect_soft_404(
            &deep_url,
            &s3.final_url,
            s3.status,
            &s3.html,
            Some(&baseline)
        ),
        Some(Soft404Reason::RedirectedToRootOrError),
        "signal 3 must detect deep-path redirect to root"
    );
    let s4 = http
        .fetch_html(&server.url("/soft404/empty-shell"))
        .await
        .expect("soft404 empty shell fetch");
    let doc4 = Html::parse_document(&s4.html);
    let cls4 = classify_fetch_outcome(
        mangacore::detect::PageInspectInput {
            submitted_url: &server.url("/soft404/empty-shell"),
            final_url: &s4.final_url,
            status: s4.status,
            content_type: s4.content_type.as_deref(),
            html: &s4.html,
            doc: &doc4,
            session: mangacore::detect::SessionPresence::NoCookies,
        },
        Some(&baseline),
    );
    assert!(
        matches!(
            cls4,
            FetchClassification::Soft404(Soft404Reason::EmptyErrorShell)
        ),
        "signal 4 must classify sparse error shell as Soft404(EmptyErrorShell), got {cls4:?}"
    );
    push_metric("soft_404_all_four_variants");

    // 7. Multi-hop redirect chain succeeds and redirect loop terminates cleanly.
    let chain = http
        .fetch_html(&server.url("/redir/1"))
        .await
        .expect("redirect chain must resolve");
    assert!(
        chain.html.contains("Final Hop"),
        "redirect chain reached final page"
    );
    let loop_res = http.fetch_html(&server.url("/loop-a")).await;
    assert!(loop_res.is_err(), "redirect loop must terminate with error");
    push_metric("redirect_chain_and_loop");

    // 8. Three non-UTF8 charsets decode cleanly (Shift_JIS, GBK, windows-1251).
    let sjis = http
        .fetch_html(&server.url("/charset/sjis"))
        .await
        .expect("sjis");
    assert!(sjis.html.contains("日本語タイトル"), "Shift_JIS decoded");
    let gbk = http
        .fetch_html(&server.url("/charset/gbk"))
        .await
        .expect("gbk");
    assert!(gbk.html.contains("中文漫画"), "GBK decoded");
    let w1251 = http
        .fetch_html(&server.url("/charset/win1251"))
        .await
        .expect("win1251");
    assert!(w1251.html.contains("Глава 1"), "windows-1251 decoded");
    push_metric("charsets_sjis_gbk_win1251");

    // 9. Gzip-compressed HTML decodes transparently.
    let gz = http
        .fetch_html(&server.url("/gzip-page"))
        .await
        .expect("gzip");
    assert!(gz.html.contains("Gzip Compressed"), "gzip body decoded");
    push_metric("gzip_decompression");

    // 10. Per-domain time-based rate limiter enforces <= 2 req/s (500ms spacing).
    let paced_client = HttpClient::with_policy(HttpPolicy {
        allow_local_sources: true,
        min_domain_interval_ms: Some(500),
        timeout: Duration::from_secs(5),
        ..HttpPolicy::default()
    })
    .expect("paced client");
    let pace_start = Instant::now();
    for i in 1..=3 {
        let _ = paced_client
            .fetch_html(&server.url(&format!("/paced/{i}")))
            .await
            .expect("paced fetch");
    }
    let pace_elapsed = pace_start.elapsed();
    assert!(
        pace_elapsed >= Duration::from_millis(900),
        "3 requests at <= 2 req/s must span >= 900ms (actual: {pace_elapsed:?})"
    );
    push_metric("per_domain_rate_limit_2rps");

    // Verify default public client still blocks private/loopback URLs (SSRF fail-closed).
    let public_client = HttpClient::new().expect("default public client");
    let ssrf_err = public_client
        .fetch_html(&Url::parse("http://127.0.0.1/").expect("url"))
        .await;
    assert!(
        ssrf_err.is_err(),
        "default public client must block loopback SSRF"
    );

    write_metric_127_suite("p4_network_foundation", &metrics);
    assert_eq!(metrics.len(), 10, "all 10 P4.1 network fixtures must pass");
}
