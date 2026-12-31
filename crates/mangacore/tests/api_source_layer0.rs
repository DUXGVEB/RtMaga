#![expect(
    clippy::too_many_lines,
    reason = "fixture-based integration tests for Layer 0 API source filter"
)]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use mangacore::CancellationToken;
use mangacore::pipeline::api_source::client::ApiRetryTiming;
use mangacore::pipeline::api_source::config::load_api_sources_from_str;
use mangacore::pipeline::api_source::router::{ApiContentKind, RoutedApiTarget, route_api_url};
use mangacore::pipeline::{
    API_USER_AGENT, ApiSourceError, ApiSourceLayer, Layer0ChapterOutcome, Layer0SeriesOutcome,
    LocalHostPolicy, MAX_PAGE_SERVER_TTL_SECS, normalize_api_host, parse_retry_after_secs,
};
use mangacore::{ApiEndpointTemplate, LearnedApiTemplates};
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use support::{MockResponse, MockServer};

fn json_ok(body: &serde_json::Value) -> MockResponse {
    MockResponse {
        status: 200,
        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
        body: body.to_string().into_bytes(),
    }
}

#[test]
fn config_validation_skips_invalid_entries_and_clamps_page_ttl() {
    let raw = json!({
        "schema_version": 1,
        "sources": [
            {
                "host": "WWW.Reader.Example.ORG.",
                "api_base": "https://api.example.org/v1",
                "path_patterns": {
                    "series_regex": "^/title/(?P<id>[a-z0-9-]+)",
                    "chapter_regex": "^/chapter/(?P<id>[a-z0-9-]+)"
                },
                "adapter_type": "rest_manga_v5",
                "global_rate_limit": { "requests_per_sec": 4.0 },
                "endpoint_rate_limits": {
                    "page_server": { "min_interval_ms": 1500 }
                },
                "language": "en",
                "cache_ttls": {
                    "metadata_secs": 86400,
                    "chapter_list_secs": 1800,
                    "page_server_secs": 99999
                },
                "enabled": true
            },
            {
                "host": "bad-regex.example.org",
                "api_base": "https://api.example.org",
                "path_patterns": { "series_regex": "[unclosed" },
                "adapter_type": "rest_manga_v5",
                "enabled": true
            },
            {
                "host": "private-ssrf.example.org",
                "api_base": "http://127.0.0.1:8080/api",
                "path_patterns": { "series_regex": "^/s/(?P<id>\\d+)" },
                "adapter_type": "rest_manga_v5",
                "enabled": true
            },
            {
                "host": "disabled.example.org",
                "api_base": "https://api.example.org",
                "path_patterns": { "series_regex": "^/s/(?P<id>\\d+)" },
                "adapter_type": "rest_manga_v5",
                "enabled": false
            },
            "not-an-object"
        ]
    })
    .to_string();

    let reg = load_api_sources_from_str(&raw, LocalHostPolicy::PublicOnly);
    assert_eq!(
        reg.len(),
        1,
        "only the single valid enabled entry must load"
    );
    assert_eq!(
        reg.skipped_invalid(),
        3,
        "invalid entries must be skipped without crashing"
    );
    let src = reg
        .get_exact("reader.example.org")
        .expect("normalized host match");
    assert_eq!(
        src.cache_ttls.page_server_secs, MAX_PAGE_SERVER_TTL_SECS,
        "page server TTL must be strictly clamped below 15 minutes"
    );
    assert!(reg.get_exact("disabled.example.org").is_none());
}

#[test]
fn url_router_matches_exact_host_then_discovery_recipe_and_normalizes() {
    let raw = json!({
        "schema_version": 1,
        "sources": [
            {
                "host": "alpha.example.org",
                "api_base": "https://api.example.org",
                "path_patterns": {
                    "series_regex": "^/title/(?P<id>[0-9a-z-]+)",
                    "chapter_regex": "^/chapter/(?P<id>[0-9a-z-]+)"
                },
                "adapter_type": "rest_manga_v5",
                "enabled": true
            }
        ]
    })
    .to_string();
    let reg = load_api_sources_from_str(&raw, LocalHostPolicy::PublicOnly);

    assert_eq!(
        normalize_api_host("WWW.Alpha.Example.ORG."),
        "alpha.example.org"
    );

    let s = route_api_url(
        "https://www.alpha.example.org/title/abc-123/slug/",
        &reg,
        None,
    )
    .expect("series route must match");
    match s {
        RoutedApiTarget::Config { parsed, .. } => {
            assert_eq!(parsed.content_kind, ApiContentKind::Series);
            assert_eq!(parsed.content_id, "abc-123");
            assert_eq!(parsed.host, "alpha.example.org");
        }
        _ => panic!("expected config route"),
    }

    let c = route_api_url(
        "https://alpha.example.org/chapter/ch-999#page=2",
        &reg,
        None,
    )
    .expect("chapter route must match");
    match c {
        RoutedApiTarget::Config { parsed, .. } => {
            assert_eq!(parsed.content_kind, ApiContentKind::Chapter);
            assert_eq!(parsed.content_id, "ch-999");
        }
        _ => panic!("expected config route"),
    }

    assert!(
        route_api_url("https://sub.alpha.example.org/title/abc-123", &reg, None).is_none(),
        "subdomain must not match exact host rule"
    );
    assert!(
        route_api_url("https://unknown.example.org/title/abc-123", &reg, None).is_none(),
        "unknown host without recipe returns None"
    );

    let recipe = LearnedApiTemplates {
        detail: None,
        chapter_pages: Some(ApiEndpointTemplate {
            method: "GET".to_owned(),
            url_template: "https://api.example.org/pages/{id}".to_owned(),
            url_param_regex: Some(r"/chapter/(?P<id>\d+)".to_owned()),
            items_pointer: Some("/images".to_owned()),
            ..Default::default()
        }),
    };
    let r = route_api_url(
        "https://recipe.example.org/series/foo/chapter/42",
        &reg,
        Some(&recipe),
    )
    .expect("saved discovery recipe must match when config misses");
    assert!(matches!(r, RoutedApiTarget::DiscoveryRecipe { .. }));
}

#[test]
fn retry_after_header_parses_delta_epoch_and_http_date() {
    let mut h1 = HeaderMap::new();
    h1.insert("retry-after", HeaderValue::from_static("12"));
    assert_eq!(parse_retry_after_secs(&h1, 1_700_000_000), Some(12));

    let mut h2 = HeaderMap::new();
    h2.insert(
        "x-ratelimit-retry-after",
        HeaderValue::from_static("1700000035"),
    );
    assert_eq!(parse_retry_after_secs(&h2, 1_700_000_000), Some(35));

    let mut h3 = HeaderMap::new();
    h3.insert(
        "retry-after",
        HeaderValue::from_static("Tue, 14 Nov 2023 22:14:00 GMT"),
    );
    assert_eq!(parse_retry_after_secs(&h3, 1_700_000_000), Some(40));
}

#[tokio::test]
async fn rest_v5_adapter_paginates_caches_checks_headers_and_handles_external() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_c = Arc::clone(&hits);

    let server = MockServer::start(move |req| {
        hits_c.fetch_add(1, Ordering::SeqCst);
        let ua = req
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            .map_or("", |(_, v)| v.as_str());
        assert_eq!(ua, API_USER_AGENT, "User-Agent must be AppName/version and never spoofed");
        assert!(
            !req.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("via")),
            "Via header must never be sent"
        );
        let query = req.query.as_deref().unwrap_or("");
        if req.path == "/manga/s1/feed" && query.contains("offset=0") {
            let mut items = Vec::new();
            for i in 1..=100 {
                items.push(json!({
                    "id": format!("ch-{i}"),
                    "attributes": { "chapter": format!("{i}"), "title": format!("Ep {i}"), "pages": 5, "externalUrl": null }
                }));
            }
            return json_ok(&json!({ "data": items, "total": 102 }));
        }
        if req.path == "/manga/s1/feed" && query.contains("offset=100") {
            return json_ok(&json!({
                "data": [
                    { "id": "ch-101", "attributes": { "chapter": "101", "title": "Ep 101", "pages": 5, "externalUrl": null } },
                    { "id": "ch-102", "attributes": { "chapter": "102", "title": "External", "pages": 0, "externalUrl": "https://publisher.example.org/read/102" } }
                ],
                "total": 102
            }));
        }
        if req.path.starts_with("/manga/s1") {
            return json_ok(&json!({
                "data": {
                    "id": "s1",
                    "attributes": {
                        "title": { "en": "Fixture Saga" },
                        "altTitles": [{ "ja": "テスト" }],
                        "description": { "en": "A fixture story." },
                        "tags": [{ "attributes": { "name": { "en": "Action" } } }]
                    },
                    "relationships": [
                        { "type": "cover_art", "attributes": { "fileName": "cov.jpg" } }
                    ]
                }
            }));
        }
        if req.path == "/chapter/ch-101" {
            return json_ok(&json!({
                "data": {
                    "id": "ch-101",
                    "attributes": { "chapter": "101", "title": "Ep 101", "pages": 2, "externalUrl": null },
                    "relationships": [{ "type": "manga", "id": "s1" }]
                }
            }));
        }
        if req.path == "/chapter/ch-102" {
            return json_ok(&json!({
                "data": {
                    "id": "ch-102",
                    "attributes": { "chapter": "102", "title": "External", "pages": 0, "externalUrl": "https://publisher.example.org/read/102" },
                    "relationships": [{ "type": "manga", "id": "s1" }]
                }
            }));
        }
        if req.path == "/at-home/server/ch-101" {
            return json_ok(&json!({
                "baseUrl": "https://cdn.example.org",
                "chapter": { "hash": "h123", "data": ["01.png", "02.png"], "dataSaver": [] }
            }));
        }
        MockResponse {
            status: 404,
            headers: Vec::new(),
            body: Vec::new(),
        }
    })
    .await;

    let cfg = json!({
        "schema_version": 1,
        "sources": [{
            "host": "reader.example.org",
            "api_base": server.base_url(),
            "path_patterns": {
                "series_regex": "^/title/(?P<id>[a-z0-9-]+)",
                "chapter_regex": "^/chapter/(?P<id>[a-z0-9-]+)"
            },
            "adapter_type": "rest_manga_v5",
            "language": "en",
            "enabled": true,
            "extra": {
                "cover_base_url": "https://uploads.example.org/covers"
            }
        }]
    })
    .to_string();

    let layer = ApiSourceLayer::from_json_str(
        &cfg,
        LocalHostPolicy::AllowLocal,
        ApiRetryTiming::ImmediateForTest,
    );
    let client = reqwest::Client::new();
    let cancel = CancellationToken::new();

    let out = layer
        .resolve_series(
            &client,
            "https://reader.example.org/title/s1",
            None,
            &cancel,
        )
        .await;
    match out {
        Layer0SeriesOutcome::Matched { series, .. } => {
            assert_eq!(series.title, "Fixture Saga");
            assert_eq!(
                series.cover_url.as_deref(),
                Some("https://uploads.example.org/covers/s1/cov.jpg")
            );
            assert_eq!(series.tags, vec!["Action"]);
            assert_eq!(
                series.chapters.len(),
                102,
                "full pagination must collect all pages"
            );
        }
        other => panic!("expected matched series, got {other:?}"),
    }

    let hits_after_first = hits.load(Ordering::SeqCst);
    let cached = layer
        .resolve_series(
            &client,
            "https://reader.example.org/title/s1",
            None,
            &cancel,
        )
        .await;
    assert!(matches!(cached, Layer0SeriesOutcome::Matched { .. }));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        hits_after_first,
        "reopening series within TTL must hit cache with zero network requests"
    );

    let ch = layer
        .resolve_chapter(
            &client,
            "https://reader.example.org/chapter/ch-101",
            None,
            &cancel,
        )
        .await;
    match ch {
        Layer0ChapterOutcome::Matched(res) => {
            assert_eq!(res.chapter_num, Some(101.0));
            assert_eq!(
                res.prev_url.as_deref(),
                Some("https://reader.example.org/chapter/ch-100")
            );
            assert_eq!(
                res.next_url.as_deref(),
                Some("https://reader.example.org/chapter/ch-102")
            );
            assert_eq!(
                res.page_urls,
                vec![
                    "https://cdn.example.org/data/h123/01.png",
                    "https://cdn.example.org/data/h123/02.png"
                ]
            );
        }
        other => panic!("expected matched chapter, got {other:?}"),
    }

    let ext = layer
        .resolve_chapter(
            &client,
            "https://reader.example.org/chapter/ch-102",
            None,
            &cancel,
        )
        .await;
    match ext {
        Layer0ChapterOutcome::TerminalError(ApiSourceError::ExternalOrEmptyChapter {
            external_url,
            ..
        }) => {
            assert_eq!(
                external_url.as_deref(),
                Some("https://publisher.example.org/read/102")
            );
        }
        other => panic!("expected ExternalOrEmptyChapter, got {other:?}"),
    }
}

#[tokio::test]
async fn error_routing_enforces_no_fallback_on_429_401_403_404_and_fallback_on_5xx_or_bad_json() {
    let rate_hits = Arc::new(AtomicUsize::new(0));
    let rate_hits_c = Arc::clone(&rate_hits);

    let server = MockServer::start(move |req| match req.path.as_str() {
        p if p.starts_with("/manga/rl") => {
            rate_hits_c.fetch_add(1, Ordering::SeqCst);
            MockResponse {
                status: 429,
                headers: vec![("Retry-After".to_owned(), "2".to_owned())],
                body: Vec::new(),
            }
        }
        p if p.starts_with("/manga/unauth") => MockResponse {
            status: 401,
            headers: Vec::new(),
            body: Vec::new(),
        },
        p if p.starts_with("/manga/forbid") => MockResponse {
            status: 403,
            headers: Vec::new(),
            body: Vec::new(),
        },
        p if p.starts_with("/manga/missing") => MockResponse {
            status: 404,
            headers: Vec::new(),
            body: Vec::new(),
        },
        p if p.starts_with("/manga/boom") => MockResponse {
            status: 503,
            headers: Vec::new(),
            body: Vec::new(),
        },
        p if p.starts_with("/manga/badjson") => MockResponse {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: b"{not valid json".to_vec(),
        },
        _ => MockResponse {
            status: 404,
            headers: Vec::new(),
            body: Vec::new(),
        },
    })
    .await;

    let cfg = json!({
        "schema_version": 1,
        "sources": [{
            "host": "err.example.org",
            "api_base": server.base_url(),
            "path_patterns": { "series_regex": "^/title/(?P<id>[a-z0-9-]+)" },
            "adapter_type": "rest_manga_v5",
            "enabled": true
        }]
    })
    .to_string();

    let layer = ApiSourceLayer::from_json_str(
        &cfg,
        LocalHostPolicy::AllowLocal,
        ApiRetryTiming::ImmediateForTest,
    );
    let client = reqwest::Client::new();
    let cancel = CancellationToken::new();

    let rl = layer
        .resolve_series(&client, "https://err.example.org/title/rl", None, &cancel)
        .await;
    match rl {
        Layer0SeriesOutcome::TerminalError(
            err @ ApiSourceError::RateLimited { attempts: 3, .. },
        ) => {
            assert!(err.blocks_fallback(), "429 must block fallback");
        }
        other => panic!("expected RateLimited after 3 attempts, got {other:?}"),
    }
    assert_eq!(
        rate_hits.load(Ordering::SeqCst),
        3,
        "must try exactly 3 times on 429"
    );

    let unauth = layer
        .resolve_series(
            &client,
            "https://err.example.org/title/unauth",
            None,
            &cancel,
        )
        .await;
    assert!(matches!(
        unauth,
        Layer0SeriesOutcome::TerminalError(ApiSourceError::Unauthorized { .. })
    ));

    let forbid = layer
        .resolve_series(
            &client,
            "https://err.example.org/title/forbid",
            None,
            &cancel,
        )
        .await;
    assert!(matches!(
        forbid,
        Layer0SeriesOutcome::TerminalError(ApiSourceError::Forbidden { .. })
    ));

    let missing = layer
        .resolve_series(
            &client,
            "https://err.example.org/title/missing",
            None,
            &cancel,
        )
        .await;
    assert!(matches!(
        missing,
        Layer0SeriesOutcome::TerminalError(ApiSourceError::NotFound { .. })
    ));

    let boom = layer
        .resolve_series(&client, "https://err.example.org/title/boom", None, &cancel)
        .await;
    assert!(
        matches!(boom, Layer0SeriesOutcome::FallbackToChain { .. }),
        "5xx must fall back to existing chain"
    );

    let bad = layer
        .resolve_series(
            &client,
            "https://err.example.org/title/badjson",
            None,
            &cancel,
        )
        .await;
    assert!(
        matches!(bad, Layer0SeriesOutcome::FallbackToChain { .. }),
        "malformed json must fall back to existing chain"
    );
}

#[tokio::test]
async fn extra_adapters_iiif_strip_manifest_book_reader_and_metadata_work() {
    let server = MockServer::start(move |req| match req.path.as_str() {
        "/metadata/item1" => json_ok(&json!({
            "metadata": { "title": "Archive Issue 1", "description": "<p>Classic</p>", "subject": ["Comics", "Public"] }
        })),
        "/item1/manifest.json" => json_ok(&json!({
            "items": [
                { "items": [{ "items": [{ "body": { "id": "https://cdn.example.org/p1.jpg" } }] }] },
                { "items": [{ "items": [{ "body": { "id": "https://cdn.example.org/p2.jpg" } }] }] }
            ]
        })),
        "/info.0.json" => json_ok(&json!({
            "num": 5, "safe_title": "Strip Five", "img": "https://cdn.example.org/s5.png", "alt": "Hover"
        })),
        "/3/info.0.json" => json_ok(&json!({
            "num": 3, "safe_title": "Strip Three", "img": "https://cdn.example.org/s3.png", "alt": "Alt3"
        })),
        "/episodes-v1.json" => json_ok(&json!([
            { "name": "ep01_Intro", "pages": { "cover": "cov.jpg", "title": "p00.jpg", "2": "p02.jpg", "1": "p01.jpg" } },
            { "name": "ep02_Next", "pages": { "1": "p01.jpg" } }
        ])),
        "/api/v1/series/b1" => json_ok(&json!({
            "id": "b1", "metadata": { "title": "Shelf Series", "summary": "Self-hosted", "genres": ["Sci-Fi"] }
        })),
        p if p.starts_with("/api/v1/series/b1/books") => json_ok(&json!({
            "content": [{ "id": "bk1", "metadata": { "title": "Vol 1", "numberSort": 1.0 }, "media": { "pagesCount": 2 } }],
            "last": true
        })),
        "/api/v1/books/bk1/pages" => json_ok(&json!([{ "number": 1 }, { "number": 2 }])),
        "/gql" => json_ok(&json!({
            "data": { "Media": { "title": { "romaji": "Meta Work" }, "description": "<b>Info</b>", "coverImage": { "large": "https://cdn.example.org/c.jpg" }, "genres": ["Drama"] } }
        })),
        _ => MockResponse { status: 404, headers: Vec::new(), body: Vec::new() },
    })
    .await;

    let base = server.base_url().as_str().trim_end_matches('/').to_owned();
    let cfg = json!({
        "schema_version": 1,
        "sources": [
            {
                "host": "archive.example.org",
                "api_base": base,
                "path_patterns": { "series_regex": "^/details/(?P<id>[a-zA-Z0-9_-]+)" },
                "adapter_type": "iiif_presentation_v3",
                "enabled": true,
                "extra": { "iiif_base_url": base }
            },
            {
                "host": "strip.example.org",
                "api_base": base,
                "path_patterns": { "chapter_regex": "^/(?P<id>\\d+)$", "series_regex": "^/(?P<id>)$" },
                "adapter_type": "single_strip_json",
                "enabled": true
            },
            {
                "host": "libre.example.org",
                "api_base": base,
                "path_patterns": {
                    "series_regex": "^/(?P<lang>[a-z]{2})/webcomics/(?P<id>[a-z0-9_-]+)\\.html$",
                    "chapter_regex": "^/(?P<lang>[a-z]{2})/webcomic/(?P<id>[a-zA-Z0-9_-]+)\\.html$",
                    "lang_group": "lang"
                },
                "adapter_type": "episode_manifest_json",
                "enabled": true,
                "extra": {
                    "manifest_path": "episodes-v1.json",
                    "page_url_template": "{base}/{episode}/hi-res/{lang}_{file}"
                }
            },
            {
                "host": "shelf.example.org",
                "api_base": base,
                "path_patterns": {
                    "series_regex": "^/series/(?P<id>[a-z0-9-]+)",
                    "chapter_regex": "^/book/(?P<id>[a-z0-9-]+)/read"
                },
                "adapter_type": "book_server_rest",
                "auth": { "type": "api_key_header", "header": "X-API-Key", "value": "secret-token" },
                "enabled": true
            },
            {
                "host": "meta.example.org",
                "api_base": format!("{base}/gql"),
                "path_patterns": { "series_regex": "^/manga/(?P<id>\\d+)" },
                "adapter_type": "metadata_graphql",
                "enabled": true,
                "extra": {
                    "graphql_query": "query($id:Int){Media(id:$id){title{romaji}}}",
                    "graphql_id_var": "id",
                    "id_is_numeric": true,
                    "metadata_item_path": "/data/Media",
                    "metadata_title_paths": ["/title/romaji"],
                    "metadata_synopsis_path": "/description",
                    "metadata_cover_path": "/coverImage/large",
                    "metadata_tags_path": "/genres"
                }
            }
        ]
    })
    .to_string();

    let layer = ApiSourceLayer::from_json_str(
        &cfg,
        LocalHostPolicy::AllowLocal,
        ApiRetryTiming::ImmediateForTest,
    );
    let client = reqwest::Client::new();
    let cancel = CancellationToken::new();

    match layer
        .resolve_series(
            &client,
            "https://archive.example.org/details/item1",
            None,
            &cancel,
        )
        .await
    {
        Layer0SeriesOutcome::Matched { series, .. } => {
            assert_eq!(series.title, "Archive Issue 1");
            assert_eq!(series.chapters.len(), 1);
            assert_eq!(
                series.cover_url.as_deref(),
                Some("https://cdn.example.org/p1.jpg")
            );
        }
        other => panic!("archive failed: {other:?}"),
    }

    match layer
        .resolve_chapter(&client, "https://strip.example.org/3/", None, &cancel)
        .await
    {
        Layer0ChapterOutcome::Matched(ch) => {
            assert_eq!(ch.page_urls, vec!["https://cdn.example.org/s3.png"]);
            assert_eq!(ch.prev_url.as_deref(), Some("https://strip.example.org/2/"));
            assert_eq!(ch.next_url.as_deref(), Some("https://strip.example.org/4/"));
        }
        other => panic!("strip failed: {other:?}"),
    }

    match layer
        .resolve_chapter(
            &client,
            "https://libre.example.org/fr/webcomic/ep01_Intro.html",
            None,
            &cancel,
        )
        .await
    {
        Layer0ChapterOutcome::Matched(ch) => {
            assert_eq!(ch.page_urls.len(), 3);
            assert!(ch.page_urls[1].ends_with("/ep01_Intro/hi-res/fr_p01.jpg"));
            assert!(ch.page_urls[2].ends_with("/ep01_Intro/hi-res/fr_p02.jpg"));
            assert!(ch.next_url.as_deref().unwrap().contains("ep02_Next"));
        }
        other => panic!("episode manifest failed: {other:?}"),
    }

    match layer
        .resolve_chapter(
            &client,
            "https://shelf.example.org/book/bk1/read",
            None,
            &cancel,
        )
        .await
    {
        Layer0ChapterOutcome::Matched(ch) => {
            assert_eq!(ch.page_urls.len(), 2);
            assert_eq!(
                ch.page_headers.get("X-API-Key").map(String::as_str),
                Some("secret-token")
            );
        }
        other => panic!("book server failed: {other:?}"),
    }

    match layer
        .resolve_series(
            &client,
            "https://meta.example.org/manga/42/meta-work",
            None,
            &cancel,
        )
        .await
    {
        Layer0SeriesOutcome::Matched { series, .. } => {
            assert!(series.metadata_only);
            assert_eq!(series.title, "Meta Work");
            assert_eq!(series.synopsis, "Info");
            assert_eq!(series.chapters.len(), 0);
        }
        other => panic!("metadata graphql failed: {other:?}"),
    }
}
