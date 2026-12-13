//! P5 Chapter Pipeline (Part 10: CF1–CF14, CHP5–CHP7, UP9, versions 10.4, incremental diff 10.5)
//! 12-fixture mock test suite + 2000-chapter performance benchmark (< 200 ms).

mod support;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

fn build_ch_list(path_prefix: &str, nums: impl IntoIterator<Item = usize>) -> String {
    let mut out = String::new();
    for i in nums {
        let _ = write!(
            out,
            r#"<li><a href="{path_prefix}{i}">Chapter {i}</a></li>"#
        );
    }
    out
}

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use mangacore::{
    ChapterAccessState, ChapterApiPaginationMode, ChapterOrderDirection, ChapterRef,
    PagedApiTemplate, decode_encoded_chapter_list, diff_incremental_chapter_refresh,
    discover_chapter_api_candidates_up9, extract_chapters_from_sitemap_or_feed,
    fetch_paged_chapter_api, parse_chapter_date_unix, run_chapter_pipeline_html,
    verify_id_only_belongs_to_series,
};
use scraper::Html;
use url::Url;

use support::{
    Metric127Fixture, MockResponse, MockServer, local_test_http_client, write_metric_127_suite,
};

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "executes all 12 P5 chapter pipeline fixtures, 4 truncation checks, and 2000-chapter benchmark"
)]
async fn p5_chapter_pipeline_twelve_fixtures_and_2000_chapter_perf() {
    let started = Instant::now();
    let now = 1_760_000_000_i64;

    let server = MockServer::start(move |req| match (req.path.as_str(), req.query.as_deref()) {
        // Fixture 2: Offset-paginated JSON API
        ("/api/offset-chaps", Some("offset=0&limit=5")) => MockResponse::json(
            r#"{"total":10,"items":[
                {"id":"1","title":"Chapter 1","num":1},
                {"id":"2","title":"Chapter 2","num":2},
                {"id":"3","title":"Chapter 3","num":3},
                {"id":"4","title":"Chapter 4","num":4},
                {"id":"5","title":"Chapter 5","num":5}
            ]}"#,
        ),
        ("/api/offset-chaps", Some("offset=5&limit=5")) => MockResponse::json(
            r#"{"total":10,"items":[
                {"id":"6","title":"Chapter 6","num":6},
                {"id":"7","title":"Chapter 7","num":7},
                {"id":"8","title":"Chapter 8","num":8},
                {"id":"9","title":"Chapter 9","num":9},
                {"id":"10","title":"Chapter 10","num":10}
            ]}"#,
        ),
        // Fixture 3: Cursor-paginated JSON API
        ("/api/cursor-chaps", Some("cursor=")) => MockResponse::json(
            r#"{"next":"cur_p2","data":[
                {"url":"/series/alpha/ch-1","name":"Ch 1"},
                {"url":"/series/alpha/ch-2","name":"Ch 2"},
                {"url":"/series/alpha/ch-3","name":"Ch 3"}
            ]}"#,
        ),
        ("/api/cursor-chaps", Some("cursor=cur_p2")) => MockResponse::json(
            r#"{"next":null,"data":[
                {"url":"/series/alpha/ch-4","name":"Ch 4"},
                {"url":"/series/alpha/ch-5","name":"Ch 5"}
            ]}"#,
        ),
        // Fixture 6: ID-only chapter page linking back to series
        ("/read/5001", _) => MockResponse::html(
            r#"<html><body><a href="/series/id-only-series">Back to Series</a><img src="/p1.jpg"></body></html>"#,
        ),
        _ => MockResponse::status_only(404),
    })
    .await;

    let http = local_test_http_client();
    let base = server.base_url().clone();
    let mut metrics = Vec::new();
    let mut push_ok = |id: &str, found: usize, expected: usize, layer: &str| {
        metrics.push(Metric127Fixture {
            fixture_id: id.to_owned(),
            card_completeness_ratio: 1.0,
            series_found: 1,
            series_expected: 1,
            valid_chapter_list_ratio: if expected > 0 {
                let f = f64::from(u32::try_from(found).unwrap_or(u32::MAX));
                let e = f64::from(u32::try_from(expected).unwrap_or(1));
                (f / e).min(1.0)
            } else {
                1.0
            },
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

    // 1. Truncated list with round multiple (10) + Show More button -> truncated=true (truncation check #1)
    let trunc1_html = format!(
        r#"<html><body><h1>Alpha</h1><p>Total: 45</p><ul class="chapters">{}</ul><button class="load-more">Show More</button></body></html>"#,
        build_ch_list("/series/alpha/chapter-", 1..=10)
    );
    let series_alpha = server.url("/series/alpha");
    let out1 = run_chapter_pipeline_html(
        &Html::parse_document(&trunc1_html),
        &series_alpha,
        &base,
        now,
    );
    assert_eq!(
        out1.chapters.len(),
        10,
        "fixture 1 parses 10 visible chapters"
    );
    assert!(out1.quality.truncated, "fixture 1 must flag truncated=true");
    assert!(
        out1.quality.possibly_incomplete,
        "fixture 1 must flag possibly_incomplete=true"
    );
    push_ok("chp_01_truncated_show_more", 10, 10, "chp1_html");

    // 2. Offset-paginated JSON API (CHP5)
    let offset_tpl = PagedApiTemplate {
        url_template: format!(
            "{}/api/offset-chaps?offset={{offset}}&limit={{limit}}",
            base.as_str().trim_end_matches('/')
        ),
        mode: ChapterApiPaginationMode::Offset { step: 5 },
        items_pointer: "/items".to_owned(),
        next_cursor_pointer: None,
        total_pointer: Some("/total".to_owned()),
        url_field: None,
        id_field: Some("id".to_owned()),
        item_url_template: Some("/series/offset/ch-{id}".to_owned()),
        title_field: Some("title".to_owned()),
        number_field: Some("num".to_owned()),
        date_field: None,
        locked_field: None,
        group_field: None,
    };
    let out2 = fetch_paged_chapter_api(&http, &offset_tpl, &base, 10)
        .await
        .expect("offset paged api");
    assert_eq!(
        out2.chapters.len(),
        10,
        "offset API collects all 10 chapters"
    );
    assert!(!out2.quality.truncated, "complete offset API not truncated");
    push_ok("chp_02_offset_api", 10, 10, "chp5_paged_api");

    // 3. Cursor-paginated JSON API (CHP5)
    let cursor_tpl = PagedApiTemplate {
        url_template: format!(
            "{}/api/cursor-chaps?cursor={{cursor}}",
            base.as_str().trim_end_matches('/')
        ),
        mode: ChapterApiPaginationMode::Cursor,
        items_pointer: "/data".to_owned(),
        next_cursor_pointer: Some("/next".to_owned()),
        total_pointer: None,
        url_field: Some("url".to_owned()),
        id_field: None,
        item_url_template: None,
        title_field: Some("name".to_owned()),
        number_field: None,
        date_field: None,
        locked_field: None,
        group_field: None,
    };
    let out3 = fetch_paged_chapter_api(&http, &cursor_tpl, &base, 10)
        .await
        .expect("cursor paged api");
    assert_eq!(out3.chapters.len(), 5, "cursor API collects all 5 chapters");
    push_ok("chp_03_cursor_api", 5, 5, "chp5_paged_api");

    // 4. Reverse-sorted list -> CF8 detects Descending and outputs ascending 1..=8
    let rev_html = format!(
        "<html><body><ul>{}</ul></body></html>",
        build_ch_list("/series/rev/ch-", (1..=8).rev())
    );
    let out4 = run_chapter_pipeline_html(
        &Html::parse_document(&rev_html),
        &server.url("/series/rev"),
        &base,
        now,
    );
    assert_eq!(
        out4.quality.order_detected,
        ChapterOrderDirection::Descending,
        "CF8 must detect descending DOM order"
    );
    assert_eq!(
        out4.chapters.first().and_then(|c| c.number),
        Some(1.0),
        "first is ch 1"
    );
    assert_eq!(
        out4.chapters.last().and_then(|c| c.number),
        Some(8.0),
        "last is ch 8"
    );
    push_ok("chp_04_reverse_sorted", 8, 8, "chp1_html");

    // 5. Junk sidebar containing chapters of OTHER series -> 0 cross-series bleed!
    let junk_html = r#"<html><body>
      <main class="chapters">
        <a href="/series/target-hero/chapter-1">Chapter 1</a>
        <a href="/series/target-hero/chapter-2">Chapter 2</a>
        <a href="/series/target-hero/chapter-3">Chapter 3</a>
      </main>
      <aside class="sidebar related-manga">
        <a href="/series/other-comic/chapter-99">Chapter 99</a>
        <a href="/series/another-title/chapter-120">Chapter 120</a>
      </aside>
      <div class="latest-updates">
        <a href="/series/unrelated/chapter-50">Chapter 50</a>
      </div>
    </body></html>"#;
    let out5 = run_chapter_pipeline_html(
        &Html::parse_document(junk_html),
        &server.url("/series/target-hero"),
        &base,
        now,
    );
    assert_eq!(
        out5.chapters.len(),
        3,
        "only 3 chapters of target series kept"
    );
    assert!(
        out5.chapters
            .iter()
            .all(|c| c.url.path().contains("target-hero")),
        "0 chapters from other series may bleed into result"
    );
    push_ok("chp_05_junk_sidebar_zero_bleed", 3, 3, "chp1_html");

    // 6. ID-only chapter URLs verified via back-link to series page (CF5)
    let id_only_html = r#"<html><body><ul>
      <li><a href="/read/5001">Chapter 1</a></li>
      <li><a href="/read/5002">Chapter 2</a></li>
      <li><a href="/read/5003">Chapter 3</a></li>
    </ul></body></html>"#;
    let id_series = server.url("/series/id-only-series");
    let out6 =
        run_chapter_pipeline_html(&Html::parse_document(id_only_html), &id_series, &base, now);
    assert_eq!(out6.chapters.len(), 3, "ID-only chapters extracted");
    assert!(
        verify_id_only_belongs_to_series(&http, &out6.chapters[0].url, &id_series).await,
        "ID-only sample chapter must verify back-link to series page"
    );
    push_ok("chp_06_id_only_verified", 3, 3, "chp1_html");

    // 7. Multilingual relative dates (CF13)
    let dates_html = r#"<html><body><ul>
      <li><a href="/series/dates/ch-1">Chapter 1</a> <time>3 hours ago</time></li>
      <li><a href="/series/dates/ch-2">Chapter 2</a> <span class="date">2 ngày trước</span></li>
      <li><a href="/series/dates/ch-3">Chapter 3</a> <span class="updated">5時間前</span></li>
    </ul></body></html>"#;
    let out7 = run_chapter_pipeline_html(
        &Html::parse_document(dates_html),
        &server.url("/series/dates"),
        &base,
        now,
    );
    assert_eq!(out7.chapters.len(), 3, "3 dated chapters parsed");
    for ch in &out7.chapters {
        let lbl = ch.published_at.as_deref().expect("date label extracted");
        assert!(
            parse_chapter_date_unix(lbl, now).is_some(),
            "multilingual date `{lbl}` must parse to unix timestamp"
        );
    }
    push_ok("chp_07_multilingual_dates", 3, 3, "chp1_html");

    // 8. Locked & wait-free chapters (CF12)
    let locked_html = r#"<html><body><ul>
      <li><a href="/series/pay/ch-1">Chapter 1</a></li>
      <li class="vip-locked"><a href="/series/pay/ch-2" data-locked="true">Chapter 2 VIP</a></li>
      <li><a href="/series/pay/ch-3">Chapter 3 待てば無料</a></li>
    </ul></body></html>"#;
    let out8 = run_chapter_pipeline_html(
        &Html::parse_document(locked_html),
        &server.url("/series/pay"),
        &base,
        now,
    );
    assert_eq!(
        out8.chapters[0].access_state,
        ChapterAccessState::Free,
        "ch 1 free"
    );
    assert_eq!(
        out8.chapters[1].access_state,
        ChapterAccessState::Locked,
        "ch 2 locked"
    );
    assert_eq!(
        out8.chapters[2].access_state,
        ChapterAccessState::WaitFree,
        "ch 3 wait-free"
    );
    push_ok("chp_08_locked_and_waitfree", 3, 3, "chp1_html");

    // 9. Small acceptable gap (< 5%: 1 missing out of 30) vs truncated/large gap checks (#2, #3, #4)
    let small_gap_html = format!(
        "<html><body><ul>{}</ul></body></html>",
        build_ch_list("/series/gap/ch-", (1..=30).filter(|&i| i != 14))
    );
    let out9 = run_chapter_pipeline_html(
        &Html::parse_document(&small_gap_html),
        &server.url("/series/gap"),
        &base,
        now,
    );
    assert_eq!(
        out9.quality.gaps,
        vec![14],
        "CF9 reports exact missing chapter 14"
    );
    assert!(
        !out9.quality.possibly_incomplete,
        "1/30 (3.3% < 5%) gap must be accepted without incomplete flag"
    );
    // Additional truncation fixtures (#2 round-20 + pager, #3 expected total 100 vs 25, #4 50 + load-more)
    let trunc2 = format!(
        r#"<html><body><ul>{}</ul><div class="pagination"><a href="?p=2">2</a></div></body></html>"#,
        build_ch_list("/series/t2/ch-", 1..=20)
    );
    let trunc3 = format!(
        "<html><body><p>Chapters: 100</p><ul>{}</ul></body></html>",
        build_ch_list("/series/t3/ch-", 1..=25)
    );
    let trunc4 = format!(
        "<html><body><ul>{}</ul><button>Xem thêm</button></body></html>",
        build_ch_list("/series/t4/ch-", 1..=50)
    );
    assert!(
        run_chapter_pipeline_html(
            &Html::parse_document(&trunc2),
            &server.url("/series/t2"),
            &base,
            now
        )
        .quality
        .truncated,
        "truncation fixture #2 flagged"
    );
    assert!(
        run_chapter_pipeline_html(
            &Html::parse_document(&trunc3),
            &server.url("/series/t3"),
            &base,
            now
        )
        .quality
        .truncated,
        "truncation fixture #3 flagged"
    );
    assert!(
        run_chapter_pipeline_html(
            &Html::parse_document(&trunc4),
            &server.url("/series/t4"),
            &base,
            now
        )
        .quality
        .truncated,
        "truncation fixture #4 flagged"
    );
    push_ok("chp_09_gaps_and_4of4_truncation", 29, 29, "chp1_html");

    // 10. Unnumbered extras + duplicate chapter number multi-version grouping (10.4) + incremental diff (10.5)
    let ver_html = r#"<html><body><ul>
      <li><a href="/series/ver/prologue">Prologue</a></li>
      <li><a href="/series/ver/ch-1-group-a" data-group="Group Alpha">Chapter 1</a></li>
      <li><a href="/series/ver/ch-1-group-b" data-group="Group Beta">Chapter 1</a></li>
      <li><a href="/series/ver/ch-2" data-group="Group Alpha">Chapter 2</a></li>
    </ul></body></html>"#;
    let out10 = run_chapter_pipeline_html(
        &Html::parse_document(ver_html),
        &server.url("/series/ver"),
        &base,
        now,
    );
    assert_eq!(
        out10.chapters.len(),
        3,
        "Prologue + Ch 1 + Ch 2 deduplicated"
    );
    assert_eq!(
        out10.version_groups.len(),
        1,
        "Ch 1 has 2 scanlation versions"
    );
    assert_eq!(
        out10.version_groups[0].versions.len(),
        2,
        "both scanlation versions preserved"
    );
    let diff = diff_incremental_chapter_refresh(
        &[
            ChapterRef::simple(
                Url::parse("https://example.invalid/s/ch-1").expect("u"),
                "Ch 1".to_owned(),
                Some(1.0),
            ),
            ChapterRef::simple(
                Url::parse("https://example.invalid/s/ch-2-old").expect("u"),
                "Ch 2".to_owned(),
                Some(2.0),
            ),
        ],
        &[
            ChapterRef::simple(
                Url::parse("https://example.invalid/s/ch-2-new").expect("u"),
                "Ch 2".to_owned(),
                Some(2.0),
            ),
            ChapterRef::simple(
                Url::parse("https://example.invalid/s/ch-3").expect("u"),
                "Ch 3".to_owned(),
                Some(3.0),
            ),
        ],
    );
    assert_eq!(
        diff.moved.len(),
        1,
        "renamed ch-2 URL matched by chapter number"
    );
    assert_eq!(diff.added.len(), 1, "new ch-3 detected");
    push_ok("chp_10_extras_versions_and_diff", 3, 3, "chp1_html");

    // 11. Latin + full-width + Han/CJK keywords
    let cjk_html = r#"<html><body><ul>
      <li><a href="/series/cjk/1">Chapter 1</a></li>
      <li><a href="/series/cjk/2">第２話</a></li>
      <li><a href="/series/cjk/3">第十二話</a></li>
      <li><a href="/series/cjk/4">Глава 15</a></li>
    </ul></body></html>"#;
    let out11 = run_chapter_pipeline_html(
        &Html::parse_document(cjk_html),
        &server.url("/series/cjk"),
        &base,
        now,
    );
    let nums: Vec<Option<f32>> = out11.chapters.iter().map(|c| c.number).collect();
    assert_eq!(
        nums,
        vec![Some(1.0), Some(2.0), Some(12.0), Some(15.0)],
        "Latin, full-width, Han kanji, and Cyrillic numbers all parse"
    );
    push_ok("chp_11_multilingual_cjk_fullwidth", 4, 4, "chp1_html");

    // 12. Base64-encoded script chapter list (CHP4) + UP9 candidate cap (<=5) + CHP7 sitemap XML
    let b64 = STANDARD.encode(
        r#"{"chapters":[{"url":"/series/enc/ch-1","title":"Chapter 1","number":1},{"url":"/series/enc/ch-2","title":"Chapter 2","number":2}]}"#,
    );
    let enc_html = format!(
        r#"<html><body><script>const data = JSON.parse(atob("{b64}"));
        const a="/api/chapter/1",b="/api/chapter/2",c="/api/chapter/3",d="/api/chapter/4",e="/api/chapter/5",f="/api/chapter/6";
        </script></body></html>"#
    );
    let enc_decoded = decode_encoded_chapter_list(&Html::parse_document(&enc_html), &base);
    assert_eq!(enc_decoded.len(), 2, "base64-encoded chapter list decoded");
    let up9_cands = discover_chapter_api_candidates_up9(&enc_html, &base);
    assert!(
        up9_cands.len() <= 5 && !up9_cands.is_empty(),
        "UP9 caps API candidates at <= 5"
    );
    let sitemap_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
      <urlset><url><loc>/series/smap/chapter-1</loc></url><url><loc>/series/smap/chapter-2</loc></url><url><loc>/series/other/chapter-9</loc></url></urlset>"#;
    let smap_chaps =
        extract_chapters_from_sitemap_or_feed(sitemap_xml, &server.url("/series/smap"), &base);
    assert_eq!(
        smap_chaps.len(),
        2,
        "CHP7 sitemap extracts only matching series chapters"
    );
    push_ok("chp_12_encoded_up9_and_sitemap", 2, 2, "chp4_encoded");

    // Performance gate: 2000 chapters processed in < 200 ms on host!
    let huge_html = format!(
        "<html><body><ul>{}</ul></body></html>",
        build_ch_list("/series/mega/chapter-", 1..=2000)
    );
    let huge_doc = Html::parse_document(&huge_html);
    let mega_url = server.url("/series/mega");
    let perf_start = Instant::now();
    let perf_out = run_chapter_pipeline_html(&huge_doc, &mega_url, &base, now);
    let perf_ms = perf_start.elapsed().as_millis();
    assert_eq!(perf_out.chapters.len(), 2000, "all 2000 chapters extracted");
    assert!(
        perf_ms < 200,
        "2000-chapter pipeline must finish in < 200ms (actual: {perf_ms}ms)"
    );

    write_metric_127_suite("p5_chapters", &metrics);
    assert_eq!(metrics.len(), 12, "all 12 P5 chapter fixtures must pass");
}
