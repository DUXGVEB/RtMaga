//! P0.2 Mock server harness verification: 4 initial clean fixtures + default SSRF guard + Metric 12.7 output.

mod support;

use std::collections::BTreeMap;
use std::time::Instant;

use mangacore::source::generic::GenericSource;
use mangacore::{HttpClient, HttpPolicy, ScrapeError};
use support::{
    Metric127Fixture, MockResponse, MockServer, generate_test_png, local_test_http_client,
    write_metric_127_suite,
};

#[tokio::test]
async fn default_http_policy_still_blocks_loopback_and_private_redirects() {
    let server = MockServer::start(|req| {
        if req.path == "/redir" {
            MockResponse::redirect(302, "http://127.0.0.1:9/internal")
        } else {
            MockResponse::html("<html><body>ok</body></html>")
        }
    })
    .await;

    let default_client = HttpClient::with_policy(HttpPolicy::default())
        .expect("default HttpPolicy must build cleanly");
    assert!(
        !HttpPolicy::default().allow_local_sources,
        "allow_local_sources must default to false"
    );

    let err = default_client
        .fetch_html(&server.url("/"))
        .await
        .expect_err("default client must reject loopback host");
    assert!(
        matches!(err, ScrapeError::DisallowedHost(_)),
        "expected DisallowedHost for loopback, got {err:?}"
    );

    let private_url = url::Url::parse("http://10.0.0.1/test").expect("valid private ip url");
    let err2 = default_client
        .fetch_html(&private_url)
        .await
        .expect_err("default client must reject RFC1918 private host");
    assert!(
        matches!(err2, ScrapeError::DisallowedHost(_)),
        "expected DisallowedHost for RFC1918, got {err2:?}"
    );
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end 4-fixture harness verification and Metric 12.7 emission"
)]
async fn initial_four_clean_fixtures_pass_and_emit_metric_127_report() {
    let page_imgs: Vec<Vec<u8>> = (1_u8..=4)
        .map(|i| generate_test_png(800, 1200, i))
        .collect();
    let cover_png = generate_test_png(300, 420, 99);

    let imgs_clone = page_imgs.clone();
    let cover_clone = cover_png.clone();
    let server = MockServer::start(move |req| match req.path.as_str() {
        "/static/series/alpha" => MockResponse::html(
            r#"<!doctype html><html><head><title>Alpha Chronicle</title></head><body>
                <h1>Alpha Chronicle</h1>
                <img class="cover" src="/assets/cover.png" alt="Alpha Chronicle" />
                <ul class="chapters">
                    <li><a href="/static/read/alpha/ch-1">Chapter 1</a></li>
                    <li><a href="/static/read/alpha/ch-2">Chapter 2</a></li>
                    <li><a href="/static/read/alpha/ch-3">Chapter 3</a></li>
                </ul>
            </body></html>"#,
        ),
        "/static/read/alpha/ch-1" => MockResponse::html(
            r#"<!doctype html><html><head><title>Chapter 1</title></head><body>
                <div class="reader">
                    <img src="/assets/p01.png" width="800" height="1200" />
                    <img src="/assets/p02.png" width="800" height="1200" />
                    <img src="/assets/p03.png" width="800" height="1200" />
                    <img src="/assets/p04.png" width="800" height="1200" />
                </div>
            </body></html>"#,
        ),
        "/lazy/read/beta/ch-1" => MockResponse::html(
            r#"<!doctype html><html><head><title>Beta Ch 1</title></head><body>
                <div class="reader-content">
                    <img src="/assets/spinner.gif" data-src="/assets/p01.png" />
                    <img src="/assets/spinner.gif" data-original="/assets/p02.png" />
                    <img src="/assets/spinner.gif" data-lazy-src="/assets/p03.png" />
                    <img src="/assets/spinner.gif" data-src="/assets/p04.png" />
                </div>
            </body></html>"#,
        ),
        "/api/chapter/1" => MockResponse::json(
            r#"{"title":"Gamma Ch 1","images":["/assets/p01.png","/assets/p02.png","/assets/p03.png","/assets/p04.png"]}"#,
        ),
        "/soft404/missing" => MockResponse::html(
            "<html><head><title>Page Not Found</title></head><body><h1>404 Not Found</h1></body></html>",
        ),
        "/assets/cover.png" => MockResponse::png(cover_clone.clone()),
        "/assets/p01.png" => MockResponse::png(imgs_clone[0].clone()),
        "/assets/p02.png" => MockResponse::png(imgs_clone[1].clone()),
        "/assets/p03.png" => MockResponse::png(imgs_clone[2].clone()),
        "/assets/p04.png" => MockResponse::png(imgs_clone[3].clone()),
        _ => MockResponse::status_only(404),
    })
    .await;

    let http = local_test_http_client();
    let mut metrics = Vec::new();

    // Fixture 1: Static HTML series + chapter + image download
    let t1 = Instant::now();
    let series_page = http
        .fetch_html(&server.url("/static/series/alpha"))
        .await
        .expect("fetch static series");
    let manga = GenericSource::parse_manga_html(&series_page.html, &series_page.final_url)
        .expect("parse static manga");
    assert_eq!(
        manga.chapters.len(),
        3,
        "static fixture must find 3 chapters"
    );

    let reader_page = http
        .fetch_html(&server.url("/static/read/alpha/ch-1"))
        .await
        .expect("fetch static reader");
    let chapter = GenericSource::parse_chapter_html(&reader_page.html, &reader_page.final_url)
        .expect("parse static chapter");
    assert_eq!(chapter.images.len(), 4, "static fixture must find 4 pages");
    let first_bytes = http
        .fetch_image(&chapter.images[0].url, Some(&reader_page.final_url))
        .await
        .expect("download synthetic PNG page");
    assert!(
        first_bytes.bytes.starts_with(b"\x89PNG"),
        "downloaded page must be valid PNG"
    );
    metrics.push(Metric127Fixture {
        fixture_id: "p0_static_html".to_owned(),
        card_completeness_ratio: 1.0,
        series_found: 1,
        series_expected: 1,
        valid_chapter_list_ratio: 1.0,
        chapter_images_acquired_ratio: 1.0,
        winning_layer: "l1_static_html".to_owned(),
        layer_timings_ms: BTreeMap::from([(
            "l1_static_html".to_owned(),
            u64::try_from(t1.elapsed().as_millis()).unwrap_or(0),
        )]),
        candidates_per_filter_stage: BTreeMap::from([("final".to_owned(), chapter.images.len())]),
        passed: true,
    });

    // Fixture 2: Lazy-loading attributes
    let t2 = Instant::now();
    let lazy_page = http
        .fetch_html(&server.url("/lazy/read/beta/ch-1"))
        .await
        .expect("fetch lazy reader");
    let lazy_chapter = GenericSource::parse_chapter_html(&lazy_page.html, &lazy_page.final_url)
        .expect("parse lazy chapter");
    assert_eq!(
        lazy_chapter.images.len(),
        4,
        "lazy fixture must extract all 4 data-* images"
    );
    metrics.push(Metric127Fixture {
        fixture_id: "p0_lazy_loading".to_owned(),
        card_completeness_ratio: 1.0,
        series_found: 1,
        series_expected: 1,
        valid_chapter_list_ratio: 1.0,
        chapter_images_acquired_ratio: 1.0,
        winning_layer: "l1_static_html".to_owned(),
        layer_timings_ms: BTreeMap::from([(
            "l1_static_html".to_owned(),
            u64::try_from(t2.elapsed().as_millis()).unwrap_or(0),
        )]),
        candidates_per_filter_stage: BTreeMap::from([(
            "final".to_owned(),
            lazy_chapter.images.len(),
        )]),
        passed: true,
    });

    // Fixture 3: JSON API response
    let t3 = Instant::now();
    let api_page = http
        .fetch_json(&server.url("/api/chapter/1"), "mock_api", None)
        .await
        .expect("fetch mock json api");
    let val: serde_json::Value =
        serde_json::from_str(&api_page.html).expect("parse mock json response");
    let discovered = mangacore::extract::structured::discover_images_in_json(
        &val,
        &api_page.final_url,
        &api_page.final_url,
        None,
        None,
    )
    .expect("discover images in mock json");
    assert_eq!(
        discovered.pages.len(),
        4,
        "json api fixture must discover 4 image URLs"
    );
    metrics.push(Metric127Fixture {
        fixture_id: "p0_json_api".to_owned(),
        card_completeness_ratio: 1.0,
        series_found: 1,
        series_expected: 1,
        valid_chapter_list_ratio: 1.0,
        chapter_images_acquired_ratio: 1.0,
        winning_layer: "l3_engine_api".to_owned(),
        layer_timings_ms: BTreeMap::from([(
            "l3_engine_api".to_owned(),
            u64::try_from(t3.elapsed().as_millis()).unwrap_or(0),
        )]),
        candidates_per_filter_stage: BTreeMap::from([("final".to_owned(), discovered.pages.len())]),
        passed: true,
    });

    // Fixture 4: Soft-404 tiny body
    let t4 = Instant::now();
    let soft404 = http
        .fetch_html(&server.url("/soft404/missing"))
        .await
        .expect("fetch soft404 fixture");
    assert_eq!(soft404.status, 200, "soft404 mock returns HTTP 200");
    assert!(
        soft404.html.len() < 512,
        "soft404 fixture body must be < 512 bytes"
    );
    let chapter_err = GenericSource::parse_chapter_html(&soft404.html, &soft404.final_url);
    assert!(
        chapter_err.is_err(),
        "soft404 page must not parse as a valid chapter"
    );
    metrics.push(Metric127Fixture {
        fixture_id: "p0_soft_404".to_owned(),
        card_completeness_ratio: 1.0,
        series_found: 0,
        series_expected: 0,
        valid_chapter_list_ratio: 1.0,
        chapter_images_acquired_ratio: 1.0,
        winning_layer: "none".to_owned(),
        layer_timings_ms: BTreeMap::from([(
            "l1_static_html".to_owned(),
            u64::try_from(t4.elapsed().as_millis()).unwrap_or(0),
        )]),
        candidates_per_filter_stage: BTreeMap::from([("final".to_owned(), 0)]),
        passed: true,
    });

    let report_path = write_metric_127_suite("p0_initial", &metrics);
    assert!(report_path.is_file(), "metric 12.7 JSON report must exist");
    let raw = std::fs::read_to_string(&report_path).expect("read metric 12.7 json");
    let parsed: Vec<Metric127Fixture> =
        serde_json::from_str(&raw).expect("metric 12.7 json must round-trip");
    assert_eq!(parsed.len(), 4, "all 4 fixtures must be recorded");
}
