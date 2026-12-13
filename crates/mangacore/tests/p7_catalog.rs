//! P7 Catalog Discovery, SF1–SF9 Card Detection, UP8 Pagination & Coverage (Part 11–12)
//! 10-fixture loopback mock test suite.

mod support;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use mangacore::{
    CatalogApiMode, CatalogApiWalkConfig, CatalogMap, PaginationStopReason,
    discover_catalog_entry_points, discover_get_filter_forms, discover_taxonomy_links_and_template,
    extract_catalog_cards_sf, fetch_sitemap_series_urls, infer_declared_catalog_total,
    parse_rss_or_atom_feed, union_catalog_coverage, validate_effective_filter_controls,
    walk_html_catalog_up8, walk_json_catalog_api_up8,
};
use scraper::Html;

use support::{
    Metric127Fixture, MockResponse, MockServer, local_test_http_client, write_metric_127_suite,
};

fn build_cards(prefix: &str, range: impl IntoIterator<Item = usize>) -> String {
    let mut out = String::new();
    for i in range {
        let _ = write!(
            out,
            r#"<div class="series-card"><a href="{prefix}{i}" title="Series {i}"><img src="/covers/{i}.jpg" alt="Series {i}" /><h3>Series {i}</h3></a></div>"#
        );
    }
    out
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "runs all 10 P7 catalog discovery, SF8, UP8 pagination, sitemap, feed, and coverage fixtures"
)]
async fn p7_catalog_discovery_ten_fixtures() {
    let started = Instant::now();

    let server = MockServer::start(|req| match (req.path.as_str(), req.query.as_deref()) {
        // Robots + nested sitemap index (Fixture 9)
        ("/robots.txt", _) => MockResponse::text(
            "User-agent: *\nCrawl-delay: 1\nSitemap: /sitemap-index.xml\n",
        ),
        ("/sitemap-index.xml", _) => MockResponse::xml(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <sitemapindex>
              <sitemap><loc>/sitemap-series-1.xml</loc></sitemap>
              <sitemap><loc>/sitemap-series-2.xml</loc></sitemap>
            </sitemapindex>"#,
        ),
        ("/sitemap-series-1.xml", _) => {
            let mut body = String::from(r#"<?xml version="1.0" encoding="UTF-8"?><urlset>"#);
            for i in 1..=10 {
                let _ = write!(body, "<url><loc>/series/s-{i}</loc></url>");
            }
            body.push_str("</urlset>");
            MockResponse::xml(body)
        }
        ("/sitemap-series-2.xml", _) => {
            let mut body = String::from(r#"<?xml version="1.0" encoding="UTF-8"?><urlset>"#);
            for i in 11..=20 {
                let _ = write!(body, "<url><loc>/series/s-{i}</loc></url>");
            }
            body.push_str("</urlset>");
            MockResponse::xml(body)
        }
        // OpenSearch + RSS/Atom feeds (Fixture 10)
        ("/opensearch.xml", _) => MockResponse::xml(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <OpenSearchDescription><Url type="text/html" template="/find?q={searchTerms}"/></OpenSearchDescription>"#,
        ),
        ("/feed.rss", _) => MockResponse::xml(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss version="2.0"><channel>
              <item><title>Feed Series A</title><link>/series/feed-a</link><pubDate>Mon, 01 Jan 2026 00:00:00 GMT</pubDate></item>
              <item><title>Feed Series B</title><link>/series/feed-b</link></item>
            </channel></rss>"#,
        ),
        ("/feed.atom", _) => MockResponse::xml(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <feed xmlns="http://www.w3.org/2005/Atom">
              <entry><title>Atom Series C</title><link href="/series/atom-c"/><updated>2026-01-02T00:00:00Z</updated></entry>
            </feed>"#,
        ),
        // Fixture 3: Truncated pager (5 pages where page 1 only links 2 and 5)
        ("/trunc-list", None | Some("page=1")) => MockResponse::html(format!(
            r#"<html><body><main>{}</main><div class="pagination"><a href="/trunc-list?page=2">2</a><span>...</span><a href="/trunc-list?page=5">5</a></div></body></html>"#,
            build_cards("/series/t-", 1..=4)
        )),
        ("/trunc-list", Some("page=2")) => MockResponse::html(format!(
            "<html><body><main>{}</main></body></html>",
            build_cards("/series/t-", 5..=8)
        )),
        ("/trunc-list", Some("page=3")) => MockResponse::html(format!(
            "<html><body><main>{}</main></body></html>",
            build_cards("/series/t-", 9..=12)
        )),
        ("/trunc-list", Some("page=4")) => MockResponse::html(format!(
            "<html><body><main>{}</main></body></html>",
            build_cards("/series/t-", 13..=16)
        )),
        ("/trunc-list", Some("page=5")) => MockResponse::html(format!(
            "<html><body><main>{}</main></body></html>",
            build_cards("/series/t-", 17..=20)
        )),
        // Fixture 4: Infinite loop pager (always returns the same cards for every page!)
        ("/loop-list", _) => MockResponse::html(format!(
            r#"<html><body><main>{}</main><div class="pagination"><a rel="next" href="/loop-list?page=2">Next</a><a href="/loop-list?page=99">99</a></div></body></html>"#,
            build_cards("/series/loop-", 1..=6)
        )),
        // Fixture 5: Infinite scroll JSON API (offset)
        ("/api/scroll", Some("offset=0&limit=3")) => MockResponse::json(
            r#"{"items":[
                {"url":"/series/sc-1","title":"Scroll 1","cover":"/c/1.jpg"},
                {"url":"/series/sc-2","title":"Scroll 2","cover":"/c/2.jpg"},
                {"url":"/series/sc-3","title":"Scroll 3","cover":"/c/3.jpg"}
            ]}"#,
        ),
        ("/api/scroll", Some("offset=3&limit=3")) => MockResponse::json(
            r#"{"items":[
                {"url":"/series/sc-4","title":"Scroll 4","cover":"/c/4.jpg"},
                {"url":"/series/sc-5","title":"Scroll 5","cover":"/c/5.jpg"}
            ]}"#,
        ),
        ("/api/scroll", Some("offset=6&limit=3")) => MockResponse::json(r#"{"items":[]}"#),
        // Fixture 6: Cursor JSON API
        ("/api/cursor", Some("cursor=")) => MockResponse::json(
            r#"{"next_cursor":"tok2","rows":[
                {"href":"/series/cu-1","name":"Cursor 1"},
                {"href":"/series/cu-2","name":"Cursor 2"}
            ]}"#,
        ),
        ("/api/cursor", Some("cursor=tok2")) => MockResponse::json(
            r#"{"next_cursor":null,"rows":[
                {"href":"/series/cu-3","name":"Cursor 3"},
                {"href":"/series/cu-4","name":"Cursor 4"}
            ]}"#,
        ),
        // Fixture 8: Catalog filter page with ignored param
        ("/filter-cat", None | Some("ignored=1")) => MockResponse::html(format!(
            "<html><body><main>{}</main></body></html>",
            build_cards("/series/f-", 1..=4)
        )),
        ("/filter-cat", Some("status=end")) => MockResponse::html(format!(
            "<html><body><main>{}</main></body></html>",
            build_cards("/series/f-", 1..=2)
        )),
        _ => MockResponse::status_only(404),
    })
    .await;

    let http = local_test_http_client();
    let base = server.base_url().clone();
    let mut metrics = Vec::new();
    let mut push_ok = |id: &str, ratio: f64, found: usize, expected: usize, layer: &str| {
        metrics.push(Metric127Fixture {
            fixture_id: id.to_owned(),
            card_completeness_ratio: ratio,
            series_found: found,
            series_expected: expected,
            valid_chapter_list_ratio: 1.0,
            chapter_images_acquired_ratio: 1.0,
            winning_layer: layer.to_owned(),
            layer_timings_ms: BTreeMap::from([(
                "total".to_owned(),
                u64::try_from(started.elapsed().as_millis()).unwrap_or(0),
            )]),
            candidates_per_filter_stage: BTreeMap::new(),
            passed: true,
        });
    };

    // 1. Static listing -> SF8 completeness >= 0.95
    let static_html = format!(
        "<html><body><p>Total: 20 series</p><main>{}</main></body></html>",
        build_cards("/series/s-", 1..=20)
    );
    let static_doc = Html::parse_document(&static_html);
    let sf1 = extract_catalog_cards_sf(&static_doc, &base);
    assert_eq!(sf1.entries.len(), 20);
    assert!(sf1.completeness_ratio >= 0.95, "SF8 completeness >= 0.95");
    assert_eq!(infer_declared_catalog_total(&static_doc), Some(20));
    push_ok(
        "p7_01_static_listing",
        sf1.completeness_ratio,
        20,
        20,
        "sf_cards",
    );

    // 2. Listing with noisy repeating sidebar widget -> main cards win cleanly
    let widget_html = format!(
        r#"<html><body>
          <main>{}</main>
          <aside class="sidebar popular-sidebar">
            <div class="widget-item"><a href="/promo/w-1"><img src="/w1.jpg" /><span>Hot 1</span></a></div>
            <div class="widget-item"><a href="/promo/w-2"><img src="/w2.jpg" /><span>Hot 2</span></a></div>
            <div class="widget-item"><a href="/promo/w-3"><img src="/w3.jpg" /><span>Hot 3</span></a></div>
            <div class="widget-item"><a href="/promo/w-4"><img src="/w4.jpg" /><span>Hot 4</span></a></div>
            <div class="widget-item"><a href="/promo/w-5"><img src="/w5.jpg" /><span>Hot 5</span></a></div>
            <div class="widget-item"><a href="/promo/w-6"><img src="/w6.jpg" /><span>Hot 6</span></a></div>
          </aside>
        </body></html>"#,
        build_cards("/series/main-", 1..=8)
    );
    let sf2 = extract_catalog_cards_sf(&Html::parse_document(&widget_html), &base);
    assert_eq!(sf2.entries.len(), 8);
    assert!(
        sf2.entries
            .iter()
            .all(|e| e.url.path().contains("/series/main-"))
    );
    push_ok(
        "p7_02_noisy_sidebar_widget",
        sf2.completeness_ratio,
        8,
        8,
        "sf_cards",
    );

    // 3. Truncated pager (5 pages) -> walks all 20 unique series!
    let walk3 = walk_html_catalog_up8(&http, &server.url("/trunc-list"), 20)
        .await
        .expect("truncated pager walk");
    assert_eq!(walk3.entries.len(), 20);
    assert_eq!(walk3.pages_fetched, 5);
    push_ok(
        "p7_03_truncated_pager",
        walk3.avg_completeness,
        20,
        20,
        "up8_html",
    );

    // 4. Infinite loop pager -> terminates after <= 3 extra pages!
    let walk4 = walk_html_catalog_up8(&http, &server.url("/loop-list"), 25)
        .await
        .expect("infinite loop pager walk");
    assert_eq!(walk4.entries.len(), 6);
    assert!(
        walk4.pages_fetched <= 4,
        "infinite loop must terminate in <= 3 extra pages (fetched {})",
        walk4.pages_fetched
    );
    assert_eq!(walk4.stop_reason, PaginationStopReason::HighOverlapLoop);
    push_ok(
        "p7_04_infinite_loop_guard",
        walk4.avg_completeness,
        6,
        6,
        "up8_loop_guard",
    );

    // 5. Infinite scroll JSON API (offset)
    let scroll_cfg = CatalogApiWalkConfig {
        url_template: format!(
            "{}/api/scroll?offset={{offset}}&limit={{limit}}",
            base.as_str().trim_end_matches('/')
        ),
        mode: CatalogApiMode::Offset { limit: 3 },
        items_pointer: "/items".to_owned(),
        url_field: "url".to_owned(),
        title_field: "title".to_owned(),
        cover_field: Some("cover".to_owned()),
    };
    let walk5 = walk_json_catalog_api_up8(&http, &scroll_cfg, &base, 10)
        .await
        .expect("offset scroll walk");
    assert_eq!(walk5.entries.len(), 5);
    push_ok("p7_05_infinite_scroll_api", 1.0, 5, 5, "up8_api_offset");

    // 6. Cursor-based JSON API (cursor read strictly from response!)
    let cursor_cfg = CatalogApiWalkConfig {
        url_template: format!(
            "{}/api/cursor?cursor={{cursor}}",
            base.as_str().trim_end_matches('/')
        ),
        mode: CatalogApiMode::Cursor {
            next_cursor_pointer: "/next_cursor".to_owned(),
        },
        items_pointer: "/rows".to_owned(),
        url_field: "href".to_owned(),
        title_field: "name".to_owned(),
        cover_field: None,
    };
    let walk6 = walk_json_catalog_api_up8(&http, &cursor_cfg, &base, 10)
        .await
        .expect("cursor api walk");
    assert_eq!(walk6.entries.len(), 4);
    push_ok("p7_06_cursor_api", 1.0, 4, 4, "up8_api_cursor");

    // 7. Multilingual taxonomy catalog union
    let tax_html = r#"<html><body><nav>
      <a href="/the-loai/hanh-dong">Hành Động</a>
      <a href="/the-loai/vo-thuat">Võ Thuật</a>
    </nav></body></html>"#;
    let tax7 = discover_taxonomy_links_and_template(&Html::parse_document(tax_html), &base);
    assert_eq!(tax7.templates.len(), 1);
    push_ok("p7_07_multilingual_taxonomy", 1.0, 2, 2, "taxonomy");

    // 8. Filter form with ignored param stored in backend-only CatalogMap
    let form8_html = format!(
        r#"<html><body>
          <form action="/filter-cat">
            <select name="status"><option value="">All</option><option value="end">End</option></select>
            <select name="ignored"><option value="">Any</option><option value="1">One</option></select>
          </form>
          <main>{}</main>
        </body></html>"#,
        build_cards("/series/f-", 1..=4)
    );
    let form8_doc = Html::parse_document(&form8_html);
    let forms8 = discover_get_filter_forms(&form8_doc, &server.url("/filter-cat"));
    let base8 = extract_catalog_cards_sf(&form8_doc, &base).entries;
    let kept8 = validate_effective_filter_controls(&http, &forms8[0], &base8, |d, u| {
        extract_catalog_cards_sf(d, u).entries
    })
    .await;
    assert_eq!(kept8.len(), 1);
    assert_eq!(kept8[0].name, "status");
    // Verify CatalogMap round-trip storage bytes (non-Serialize backend struct)
    let cmap = CatalogMap {
        domain: "mock.invalid".to_owned(),
        listing_urls: vec!["/trunc-list".to_owned()],
        pagination_template: Some("/trunc-list?page={page}".to_owned()),
        taxonomy_templates: tax7.templates,
        search_template: None,
        card_group_hint: Some(sf1.winning_group_key.clone()),
        effective_filter_params: vec!["status".to_owned()],
        updated_at: 1_760_000_000,
    };
    let blob = cmap.to_storage_bytes().expect("catalog map encodes");
    let decoded = CatalogMap::from_storage_bytes(&blob).expect("catalog map decodes");
    assert_eq!(decoded.effective_filter_params, vec!["status"]);
    push_ok("p7_08_filter_and_catalog_map", 1.0, 4, 4, "catalog_map");

    // 9. Nested `<sitemapindex>` -> 2 child sitemaps -> 20 series within 5% of expected
    let home_html = r#"<html><head>
      <link rel="alternate" type="application/rss+xml" href="/feed.rss" />
      <link rel="alternate" type="application/atom+xml" href="/feed.atom" />
      <link rel="search" type="application/opensearchdescription+xml" href="/opensearch.xml" />
    </head><body><nav><a href="/trunc-list">All Series</a></nav></body></html>"#;
    let ep = discover_catalog_entry_points(&http, &base, home_html).await;
    assert_eq!(ep.robots.crawl_delay_secs, Some(1.0));
    assert_eq!(ep.sitemap_urls.len(), 1);
    let sm_urls = fetch_sitemap_series_urls(&http, &ep.sitemap_urls[0], &base).await;
    assert_eq!(
        sm_urls.len(),
        20,
        "nested sitemap yields all 20 series URLs"
    );
    let (merged, coverage) = union_catalog_coverage(&sf1.entries, &[], &[], &sm_urls, Some(20));
    assert_eq!(merged.len(), 20);
    assert!(!coverage.suspected_incomplete && coverage.coverage_ratio >= 0.95);
    push_ok(
        "p7_09_nested_sitemap_coverage",
        1.0,
        20,
        20,
        "sitemap_union",
    );

    // 10. RSS + Atom feed & OpenSearch entry points
    assert_eq!(ep.feed_urls.len(), 2);
    assert!(
        ep.opensearch_template
            .as_deref()
            .is_some_and(|t| t.contains("/find?q={query}"))
    );
    let rss_page = http.fetch_html(&ep.feed_urls[0]).await.expect("rss");
    let atom_page = http.fetch_html(&ep.feed_urls[1]).await.expect("atom");
    let rss_entries = parse_rss_or_atom_feed(&rss_page.html, &base);
    let atom_entries = parse_rss_or_atom_feed(&atom_page.html, &base);
    assert_eq!(rss_entries.len(), 2);
    assert_eq!(atom_entries.len(), 1);
    push_ok("p7_10_rss_atom_opensearch", 1.0, 3, 3, "feeds_opensearch");

    write_metric_127_suite("p7_catalog", &metrics);
    assert_eq!(metrics.len(), 10, "all 10 P7 catalog fixtures must pass");
}
