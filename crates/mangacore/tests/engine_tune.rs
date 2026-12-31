#![expect(
    clippy::too_many_lines,
    clippy::format_push_string,
    reason = "comprehensive engine tuning test fixtures"
)]

mod support;

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{ImageFormat, RgbImage};
use mangacore::engine_tune::{
    CanvasReadPolicy, DomainEngineRule, EngineKind, EngineTuneValidationError, MangaTargetKind,
    PickedElementSample, PreviewChangeKind, SavedFilterRule, SourceTargetKind, StoppedEngine,
    UrlHostPolicy, apply_chapter_level, apply_manga_filter_rule, apply_manga_level,
    apply_source_filter_rule, apply_source_level, build_chapter_expand_click_js,
    build_chapter_level_pool, build_manga_level_pool, build_source_level_pool, clamp_engine_level,
    compute_chapter_list_preview_diff, compute_image_list_preview_diff, detect_canvas_reading_area,
    extract_baseline_manga_snapshot, normalize_rule_domain, sanitize_picked_samples,
    search_manga_filter, search_source_filter, snapshot_from_catalog_page, validate_css_selector,
    validate_safe_http_url,
};
use mangacore::pipeline::constants::{
    ENGINE_TUNE_HOLD_MS, ENGINE_TUNE_MAX_LEVEL, ENGINE_TUNE_MIN_LEVEL,
    ENGINE_TUNE_PREVIEW_MAX_IMAGES, ENGINE_TUNE_WATCHDOG_SECS,
};
use mangacore::url_manga::download::{
    LayerPinMode, download_single_chapter_with_pin_mode, download_single_chapter_with_policy,
    download_single_chapter_with_report,
};
use mangacore::url_manga::failure::parse_canvas_signal_counts;
use mangacore::url_manga::meta::{
    FoundChapter, collect_expanded_chapters_static, extract_chapter_list,
};
use mangacore::url_manga::{
    EXTRACT_MEDIA_SCRIPT, UrlMangaError, WAIT_SPA, WebViewBridge, WebViewTab, build_http_client,
};
use mangacore::{CancellationToken, UrlKind, parse_catalog_html};
use support::{MockResponse, MockServer};
use url::Url;

fn build_manga_fixture_html() -> String {
    let mut imgs = String::new();
    for i in 1..=10 {
        imgs.push_str(&format!(
            "<img class=\"page-img\" data-src=\"https://cdn.example.invalid/ch1/p{i:02}.jpg\" width=\"800\" height=\"1200\">"
        ));
    }
    let mut extras = String::new();
    for i in 1..=45 {
        extras.push_str(&format!(
            "<img class=\"extra-note\" src=\"https://cdn.example.invalid/extra/e{i:02}.jpg\" width=\"300\" height=\"400\">"
        ));
    }
    format!(
        r#"<!doctype html>
<html>
<head><title>Hero Quest - Chapter 1</title></head>
<body>
  <header><a class="home-btn" href="/series/hero-quest">Home</a></header>
  <h1 class="series-heading">Hero Quest</h1>
  <img class="series-cover" src="https://cdn.example.invalid/covers/hero.jpg" width="320" height="480">
  <div class="genre-list"><a class="genre-tag" href="/tag/action">Action</a><a class="genre-tag" href="/tag/fantasy">Fantasy</a></div>
  <main class="reader-wrap">{imgs}</main>
  <aside class="bonus-strip">{extras}</aside>
  <nav class="chapter-nav">
    <a class="prev-chap" rel="prev" href="/series/hero-quest/ch-0">Prev</a>
    <a class="next-chap" rel="next" href="/series/hero-quest/ch-2">Next</a>
  </nav>
  <ul class="chap-list">
    <li><a class="chap-item" href="/series/hero-quest/ch-1">Chapter 1</a></li>
    <li><a class="chap-item" href="/series/hero-quest/ch-2">Chapter 2</a></li>
  </ul>
</body>
</html>"#
    )
}

fn build_source_fixture_html() -> String {
    let mut cards = String::new();
    for i in 1..=10 {
        cards.push_str(&format!(
            r#"<article class="comic-card"><a class="card-link" href="/manga/story-{i}" title="Story {i}"><img class="card-cover" src="https://cdn.example.invalid/cov/s{i}.jpg"><h3 class="card-title">Story {i}</h3></a></article>"#
        ));
    }
    let mut extras = String::new();
    for i in 11..=55 {
        extras.push_str(&format!(
            r#"<div class="side-promo"><a href="/manga/extra-{i}">Extra Story {i}</a></div>"#
        ));
    }
    format!(
        r#"<!doctype html>
<html>
<head><title>Catalog Hub</title></head>
<body>
  <form action="/search" method="get"><input class="search-field" type="search" name="q"></form>
  <div class="filter-bar"><a class="tag-pill" href="/tag/action">Action</a><a class="tag-pill" href="/tag/drama">Drama</a></div>
  <section class="catalog-grid">{cards}</section>
  <aside class="sidebar-links">{extras}</aside>
  <div class="pager"><a class="next-page-link" rel="next" href="/browse?page=2">Next</a></div>
</body>
</html>"#
    )
}

#[test]
fn manga_level_tuning_0_plus_minus_1_and_40_from_origin() {
    assert_eq!(ENGINE_TUNE_MIN_LEVEL, -40);
    assert_eq!(ENGINE_TUNE_MAX_LEVEL, 40);
    assert_eq!(ENGINE_TUNE_HOLD_MS, 200);
    assert_eq!(ENGINE_TUNE_WATCHDOG_SECS, 60);
    assert_eq!(ENGINE_TUNE_PREVIEW_MAX_IMAGES, 10);

    let url = Url::parse("https://reader.example.invalid/series/hero-quest/ch-1").expect("url");
    let html = build_manga_fixture_html();
    let baseline = extract_baseline_manga_snapshot(&html, &url, StoppedEngine::MangaStaticHtml);
    assert_eq!(baseline.images.len(), 10, "baseline should have 10 pages");

    let pool = build_manga_level_pool(
        &html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &baseline.images,
    );
    let origin_imgs = apply_manga_level(&pool, 0);
    let expanded_one = apply_manga_level(&pool, 1);
    let expanded_max = apply_manga_level(&pool, 40);
    let expanded_over = apply_manga_level(&pool, 99);
    let narrowed_one = apply_manga_level(&pool, -1);
    let narrowed_max = apply_manga_level(&pool, -40);
    let narrowed_under = apply_manga_level(&pool, -99);

    assert_eq!(
        origin_imgs, baseline.images,
        "level 0 must match origin exactly"
    );
    assert!(
        expanded_one.len() >= origin_imgs.len(),
        "+1 must not shrink from 0"
    );
    assert!(
        expanded_max.len() >= expanded_one.len(),
        "+40 must expand monotonically"
    );
    assert!(
        expanded_max.len() >= origin_imgs.len() + 40,
        "+40 must support >=40 additions"
    );
    assert_eq!(
        expanded_over, expanded_max,
        "levels above +40 must clamp to +40"
    );
    assert!(
        narrowed_one.len() <= origin_imgs.len(),
        "-1 must narrow from 0"
    );
    assert!(
        narrowed_max.len() <= narrowed_one.len(),
        "-40 must narrow further than -1"
    );
    assert_eq!(
        narrowed_under, narrowed_max,
        "levels below -40 must clamp to -40"
    );

    let diff_40 = compute_image_list_preview_diff(&origin_imgs, &expanded_max);
    assert!(diff_40.has_changes, "diff must mark changes");
    assert!(diff_40.added_count >= 40, "must detect >=40 added images");
    assert_eq!(
        diff_40.visible_images.len(),
        10,
        "preview caps at 10 images"
    );
    assert_eq!(
        diff_40.overflow_count,
        diff_40.image_changes.len() - 10,
        "overflow must equal remaining count"
    );
    assert!(
        diff_40
            .visible_images
            .iter()
            .all(|item| item.change == PreviewChangeKind::Added),
        "positive expansion labels items as Added"
    );

    let diff_zero = compute_image_list_preview_diff(&origin_imgs, &origin_imgs);
    assert!(
        !diff_zero.has_changes,
        "identical result must report no changes"
    );
}

#[test]
fn source_level_tuning_0_plus_minus_1_and_40_from_origin() {
    let url = Url::parse("https://source.example.invalid/browse?page=1").expect("url");
    let html = build_source_fixture_html();
    let cat = parse_catalog_html(&html, &url, UrlKind::CatalogPage).expect("catalog");
    assert_eq!(cat.entries.len(), 10, "baseline catalog has 10 cards");

    let pool = build_source_level_pool(&html, &url, &cat.entries);
    let origin_cards = apply_source_level(&pool, 0);
    let expanded_one = apply_source_level(&pool, 1);
    let expanded_max = apply_source_level(&pool, 40);
    let narrowed_one = apply_source_level(&pool, -1);
    let narrowed_max = apply_source_level(&pool, -40);

    assert_eq!(origin_cards.len(), 10, "level 0 preserves baseline cards");
    assert!(
        expanded_one.len() >= origin_cards.len(),
        "+1 expands or keeps cards"
    );
    assert!(
        expanded_max.len() >= origin_cards.len() + 40,
        "+40 expands up to 40+ cards"
    );
    assert!(narrowed_one.len() <= origin_cards.len(), "-1 narrows cards");
    assert!(
        narrowed_max.len() <= narrowed_one.len(),
        "-40 narrows to minimum"
    );
}

#[test]
fn undo_works_once_until_next_confirmation_and_domain_rules_separate_manga_and_source() {
    let mut manga_rule = DomainEngineRule::default_for(
        normalize_rule_domain("https://www.hub.example.invalid/ch/1"),
        EngineKind::Manga,
        StoppedEngine::MangaStaticHtml,
    );
    let mut source_rule = DomainEngineRule::default_for(
        normalize_rule_domain("https://hub.example.invalid/browse"),
        EngineKind::Source,
        StoppedEngine::SourceGenericHtml,
    );

    assert_eq!(manga_rule.domain, "hub.example.invalid");
    assert_eq!(source_rule.domain, "hub.example.invalid");
    assert_ne!(manga_rule.kind, source_rule.kind);
    assert_eq!(manga_rule.undo_level, None);

    manga_rule.apply_confirmed_level(12, 100);
    assert_eq!(manga_rule.active_level, 12);
    assert_eq!(manga_rule.undo_level, Some(0));

    let undone = manga_rule.apply_undo_level(105);
    assert_eq!(
        undone,
        Some(0),
        "first undo restores previous confirmed level"
    );
    assert_eq!(manga_rule.active_level, 0);
    assert_eq!(manga_rule.undo_level, None, "undo disabled after 1 use");
    assert_eq!(
        manga_rule.apply_undo_level(106),
        None,
        "second undo must do nothing until next confirm"
    );

    manga_rule.apply_confirmed_level(-40, 110);
    assert_eq!(manga_rule.active_level, clamp_engine_level(-40));
    assert_eq!(manga_rule.undo_level, Some(0));
    assert_eq!(
        source_rule.active_level, 0,
        "source rule stays isolated from manga rule"
    );

    source_rule.apply_confirmed_filter(
        SavedFilterRule {
            filter_name: "old_filter".to_owned(),
            selectors: BTreeMap::from([("manga_cards".to_owned(), ".old-card".to_owned())]),
            exclude_selectors: Vec::new(),
            min_image_edge: None,
            allow_outside_main: false,
        },
        200,
    );
    source_rule.apply_confirmed_filter(
        SavedFilterRule {
            filter_name: "new_filter".to_owned(),
            selectors: BTreeMap::from([("manga_cards".to_owned(), ".comic-card".to_owned())]),
            exclude_selectors: Vec::new(),
            min_image_edge: None,
            allow_outside_main: false,
        },
        210,
    );
    assert!(
        source_rule.restore_previous_filter(220),
        "restore previous rule must succeed"
    );
    assert_eq!(
        source_rule
            .active_filter
            .as_ref()
            .map(|r| r.filter_name.as_str()),
        Some("old_filter")
    );
    assert!(
        !source_rule.restore_previous_filter(221),
        "no older rule left"
    );

    let checksum_ok = source_rule.compute_checksum();
    let mut tampered = source_rule.clone();
    tampered.active_level = 33;
    assert_ne!(
        checksum_ok,
        tampered.compute_checksum(),
        "corrupt/tampered rule fails checksum"
    );
}

#[test]
fn manga_report_wrong_full_partial_empty_and_exhausted_filters_with_cross_chapter_check() {
    let url = Url::parse("https://reader.example.invalid/series/hero-quest/ch-1").expect("url");
    let html = build_manga_fixture_html();
    let baseline = extract_baseline_manga_snapshot(&html, &url, StoppedEngine::MangaStaticHtml);

    assert_eq!(MangaTargetKind::StoryImages.required_samples(), 2);
    assert_eq!(MangaTargetKind::Title.required_samples(), 1);

    let full_samples = vec![
        PickedElementSample {
            target_key: "story_images".to_owned(),
            selector: "img.page-img".to_owned(),
            general_selector: "main.reader-wrap img.page-img".to_owned(),
            ancestor_selectors: vec!["main.reader-wrap".to_owned()],
            tag_name: "img".to_owned(),
            href: None,
            image_url: Some("https://cdn.example.invalid/ch1/p01.jpg".to_owned()),
            text_preview: String::new(),
            width: 800,
            height: 1200,
            dom_path: "main.reader-wrap > img.page-img".to_owned(),
            element_id: None,
            class_tokens: vec!["page-img".to_owned()],
        },
        PickedElementSample {
            target_key: "story_images".to_owned(),
            selector: "img.page-img".to_owned(),
            general_selector: "main.reader-wrap img.page-img".to_owned(),
            ancestor_selectors: vec!["main.reader-wrap".to_owned()],
            tag_name: "img".to_owned(),
            href: None,
            image_url: Some("https://cdn.example.invalid/ch1/p02.jpg".to_owned()),
            text_preview: String::new(),
            width: 800,
            height: 1200,
            dom_path: "main.reader-wrap > img.page-img".to_owned(),
            element_id: None,
            class_tokens: vec!["page-img".to_owned()],
        },
        PickedElementSample {
            target_key: "title".to_owned(),
            selector: "h1.series-heading".to_owned(),
            general_selector: "h1.series-heading".to_owned(),
            ancestor_selectors: Vec::new(),
            tag_name: "h1".to_owned(),
            href: None,
            image_url: None,
            text_preview: "Hero Quest".to_owned(),
            width: 300,
            height: 40,
            dom_path: "h1.series-heading".to_owned(),
            element_id: None,
            class_tokens: vec!["series-heading".to_owned()],
        },
        PickedElementSample {
            target_key: "cover".to_owned(),
            selector: "img.series-cover".to_owned(),
            general_selector: "img.series-cover".to_owned(),
            ancestor_selectors: Vec::new(),
            tag_name: "img".to_owned(),
            href: None,
            image_url: Some("https://cdn.example.invalid/covers/hero.jpg".to_owned()),
            text_preview: String::new(),
            width: 320,
            height: 480,
            dom_path: "img.series-cover".to_owned(),
            element_id: None,
            class_tokens: vec!["series-cover".to_owned()],
        },
        PickedElementSample {
            target_key: "tags".to_owned(),
            selector: "a.genre-tag".to_owned(),
            general_selector: "div.genre-list a.genre-tag".to_owned(),
            ancestor_selectors: vec!["div.genre-list".to_owned()],
            tag_name: "a".to_owned(),
            href: Some("https://reader.example.invalid/tag/action".to_owned()),
            image_url: None,
            text_preview: "Action".to_owned(),
            width: 60,
            height: 24,
            dom_path: "div.genre-list > a.genre-tag".to_owned(),
            element_id: None,
            class_tokens: vec!["genre-tag".to_owned()],
        },
        PickedElementSample {
            target_key: "chapter_list".to_owned(),
            selector: "a.chap-item".to_owned(),
            general_selector: "ul.chap-list a.chap-item".to_owned(),
            ancestor_selectors: vec!["ul.chap-list".to_owned()],
            tag_name: "a".to_owned(),
            href: Some("https://reader.example.invalid/series/hero-quest/ch-2".to_owned()),
            image_url: None,
            text_preview: "Chapter 2".to_owned(),
            width: 120,
            height: 28,
            dom_path: "ul.chap-list > a.chap-item".to_owned(),
            element_id: None,
            class_tokens: vec!["chap-item".to_owned()],
        },
        PickedElementSample {
            target_key: "prev_chapter".to_owned(),
            selector: "a.prev-chap".to_owned(),
            general_selector: "nav.chapter-nav a.prev-chap".to_owned(),
            ancestor_selectors: vec!["nav.chapter-nav".to_owned()],
            tag_name: "a".to_owned(),
            href: Some("https://reader.example.invalid/series/hero-quest/ch-0".to_owned()),
            image_url: None,
            text_preview: "Prev".to_owned(),
            width: 80,
            height: 30,
            dom_path: "nav.chapter-nav > a.prev-chap".to_owned(),
            element_id: None,
            class_tokens: vec!["prev-chap".to_owned()],
        },
        PickedElementSample {
            target_key: "next_chapter".to_owned(),
            selector: "a.next-chap".to_owned(),
            general_selector: "nav.chapter-nav a.next-chap".to_owned(),
            ancestor_selectors: vec!["nav.chapter-nav".to_owned()],
            tag_name: "a".to_owned(),
            href: Some("https://reader.example.invalid/series/hero-quest/ch-2".to_owned()),
            image_url: None,
            text_preview: "Next".to_owned(),
            width: 80,
            height: 30,
            dom_path: "nav.chapter-nav > a.next-chap".to_owned(),
            element_id: None,
            class_tokens: vec!["next-chap".to_owned()],
        },
        PickedElementSample {
            target_key: "home_button".to_owned(),
            selector: "a.home-btn".to_owned(),
            general_selector: "a.home-btn".to_owned(),
            ancestor_selectors: Vec::new(),
            tag_name: "a".to_owned(),
            href: Some("https://reader.example.invalid/series/hero-quest".to_owned()),
            image_url: None,
            text_preview: "Home".to_owned(),
            width: 60,
            height: 30,
            dom_path: "a.home-btn".to_owned(),
            element_id: None,
            class_tokens: vec!["home-btn".to_owned()],
        },
    ];

    let sanitized = sanitize_picked_samples(
        EngineKind::Manga,
        &full_samples,
        Some(&url),
        UrlHostPolicy::PublicOnly,
    )
    .expect("all valid samples pass sanitization");
    let full_res = search_manga_filter(
        &html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &sanitized,
        &baseline,
    );
    assert!(
        full_res.matched,
        "full manga selection must match winning filter"
    );
    let win_rule = full_res.winning_rule.expect("winning rule");

    let ch2_url = Url::parse("https://reader.example.invalid/series/hero-quest/ch-2").expect("url");
    let ch2_html = html.replace("/ch1/", "/ch2/");
    let ch2_base =
        extract_baseline_manga_snapshot(&ch2_html, &ch2_url, StoppedEngine::MangaStaticHtml);
    let ch2_applied = apply_manga_filter_rule(
        &ch2_html,
        &ch2_url,
        StoppedEngine::MangaStaticHtml,
        &win_rule,
        &ch2_base,
    );
    assert_eq!(
        ch2_applied.images.len(),
        10,
        "winning rule must generalize to chapter 2"
    );

    let partial_res = search_manga_filter(
        &html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &sanitized[2..3],
        &baseline,
    );
    assert!(
        partial_res.matched,
        "partial selection keeps engine auto-detection for unselected targets"
    );
    assert_eq!(
        partial_res.extracted.images.len(),
        10,
        "unselected images stay auto-detected"
    );

    let empty_res =
        search_manga_filter(&html, &url, StoppedEngine::MangaStaticHtml, &[], &baseline);
    assert!(
        empty_res.matched,
        "empty selection still runs baseline engine"
    );
    assert!(
        !empty_res.diff.has_changes,
        "empty selection produces no spurious diff"
    );

    let impossible = vec![PickedElementSample {
        target_key: "story_images".to_owned(),
        selector: "img.does-not-exist".to_owned(),
        general_selector: "img.does-not-exist".to_owned(),
        ancestor_selectors: Vec::new(),
        tag_name: "img".to_owned(),
        href: None,
        image_url: Some("https://cdn.example.invalid/missing/999.jpg".to_owned()),
        text_preview: String::new(),
        width: 800,
        height: 1200,
        dom_path: "img.does-not-exist".to_owned(),
        element_id: None,
        class_tokens: vec!["does-not-exist".to_owned()],
    }];
    let exhausted = search_manga_filter(
        &html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &impossible,
        &baseline,
    );
    assert!(
        !exhausted.matched,
        "unmatched target must exhaust filters and keep old baseline"
    );
    assert_eq!(
        exhausted.extracted, baseline,
        "exhausted search must keep previous result intact"
    );
}

#[test]
fn source_report_wrong_full_partial_empty_and_cross_page_verification() {
    let url = Url::parse("https://source.example.invalid/browse?page=1").expect("url");
    let html = build_source_fixture_html();
    let cat = parse_catalog_html(&html, &url, UrlKind::CatalogPage).expect("catalog");
    let baseline = snapshot_from_catalog_page(&cat);

    assert_eq!(SourceTargetKind::MangaCards.required_samples(), 2);

    let samples = vec![
        PickedElementSample {
            target_key: "manga_cards".to_owned(),
            selector: "article.comic-card".to_owned(),
            general_selector: "section.catalog-grid article.comic-card".to_owned(),
            ancestor_selectors: vec!["section.catalog-grid".to_owned()],
            tag_name: "article".to_owned(),
            href: Some("https://source.example.invalid/manga/story-1".to_owned()),
            image_url: Some("https://cdn.example.invalid/cov/s1.jpg".to_owned()),
            text_preview: "Story 1".to_owned(),
            width: 200,
            height: 300,
            dom_path: "section.catalog-grid > article.comic-card".to_owned(),
            element_id: None,
            class_tokens: vec!["comic-card".to_owned()],
        },
        PickedElementSample {
            target_key: "manga_cards".to_owned(),
            selector: "article.comic-card".to_owned(),
            general_selector: "section.catalog-grid article.comic-card".to_owned(),
            ancestor_selectors: vec!["section.catalog-grid".to_owned()],
            tag_name: "article".to_owned(),
            href: Some("https://source.example.invalid/manga/story-2".to_owned()),
            image_url: Some("https://cdn.example.invalid/cov/s2.jpg".to_owned()),
            text_preview: "Story 2".to_owned(),
            width: 200,
            height: 300,
            dom_path: "section.catalog-grid > article.comic-card".to_owned(),
            element_id: None,
            class_tokens: vec!["comic-card".to_owned()],
        },
        PickedElementSample {
            target_key: "title".to_owned(),
            selector: "h3.card-title".to_owned(),
            general_selector: "h3.card-title".to_owned(),
            ancestor_selectors: Vec::new(),
            tag_name: "h3".to_owned(),
            href: None,
            image_url: None,
            text_preview: "Story 1".to_owned(),
            width: 180,
            height: 24,
            dom_path: "h3.card-title".to_owned(),
            element_id: None,
            class_tokens: vec!["card-title".to_owned()],
        },
        PickedElementSample {
            target_key: "cover".to_owned(),
            selector: "img.card-cover".to_owned(),
            general_selector: "img.card-cover".to_owned(),
            ancestor_selectors: Vec::new(),
            tag_name: "img".to_owned(),
            href: None,
            image_url: Some("https://cdn.example.invalid/cov/s1.jpg".to_owned()),
            text_preview: String::new(),
            width: 200,
            height: 280,
            dom_path: "img.card-cover".to_owned(),
            element_id: None,
            class_tokens: vec!["card-cover".to_owned()],
        },
        PickedElementSample {
            target_key: "next_page".to_owned(),
            selector: "a.next-page-link".to_owned(),
            general_selector: "div.pager a.next-page-link".to_owned(),
            ancestor_selectors: vec!["div.pager".to_owned()],
            tag_name: "a".to_owned(),
            href: Some("https://source.example.invalid/browse?page=2".to_owned()),
            image_url: None,
            text_preview: "Next".to_owned(),
            width: 60,
            height: 28,
            dom_path: "div.pager > a.next-page-link".to_owned(),
            element_id: None,
            class_tokens: vec!["next-page-link".to_owned()],
        },
        PickedElementSample {
            target_key: "tag_filter".to_owned(),
            selector: "a.tag-pill".to_owned(),
            general_selector: "div.filter-bar a.tag-pill".to_owned(),
            ancestor_selectors: vec!["div.filter-bar".to_owned()],
            tag_name: "a".to_owned(),
            href: Some("https://source.example.invalid/tag/action".to_owned()),
            image_url: None,
            text_preview: "Action".to_owned(),
            width: 60,
            height: 24,
            dom_path: "div.filter-bar > a.tag-pill".to_owned(),
            element_id: None,
            class_tokens: vec!["tag-pill".to_owned()],
        },
        PickedElementSample {
            target_key: "search_box".to_owned(),
            selector: "input.search-field".to_owned(),
            general_selector: "input.search-field".to_owned(),
            ancestor_selectors: Vec::new(),
            tag_name: "input".to_owned(),
            href: None,
            image_url: None,
            text_preview: String::new(),
            width: 240,
            height: 36,
            dom_path: "form > input.search-field".to_owned(),
            element_id: None,
            class_tokens: vec!["search-field".to_owned()],
        },
    ];

    let sanitized = sanitize_picked_samples(
        EngineKind::Source,
        &samples,
        Some(&url),
        UrlHostPolicy::PublicOnly,
    )
    .expect("source samples valid");
    let res = search_source_filter(&html, &url, &sanitized, &baseline);
    assert!(
        res.matched,
        "source filter search must match all 6 picked targets"
    );
    let win = res.winning_rule.expect("winning source rule");

    let page2_url = Url::parse("https://source.example.invalid/browse?page=2").expect("url");
    let page2_html = html.replace("/manga/story-", "/manga/page2-story-");
    let p2_applied = apply_source_filter_rule(&page2_html, &page2_url, &win, &baseline);
    assert_eq!(
        p2_applied.cards.len(),
        10,
        "source filter must cross-check on page 2"
    );

    let partial = search_source_filter(&html, &url, &sanitized[4..5], &baseline);
    assert!(
        partial.matched,
        "partial source selection leaves other fields to auto engine"
    );
    let empty = search_source_filter(&html, &url, &[], &baseline);
    assert!(empty.matched, "empty source selection keeps baseline");
}

#[test]
fn selector_and_url_security_validation_blocks_injection_and_ssrf() {
    assert_eq!(
        validate_css_selector("   "),
        Err(EngineTuneValidationError::EmptySelector)
    );
    assert_eq!(
        validate_css_selector("img; javascript:alert(1)"),
        Err(EngineTuneValidationError::UnsafeSelector)
    );
    assert_eq!(
        validate_css_selector("div { background: url(https://x.invalid/a.png) }"),
        Err(EngineTuneValidationError::UnsafeSelector)
    );
    assert_eq!(
        validate_css_selector("div[broken"),
        Err(EngineTuneValidationError::InvalidCssSelector)
    );
    assert!(validate_css_selector("main.reader > img.page").is_ok());

    let base = Url::parse("https://reader.example.invalid/ch/1").expect("url");
    assert_eq!(
        validate_safe_http_url(
            "javascript:alert(1)",
            Some(&base),
            UrlHostPolicy::PublicOnly
        ),
        Err(EngineTuneValidationError::UnsafeUrlScheme)
    );
    assert_eq!(
        validate_safe_http_url("file:///etc/passwd", Some(&base), UrlHostPolicy::PublicOnly),
        Err(EngineTuneValidationError::UnsafeUrlScheme)
    );
    assert_eq!(
        validate_safe_http_url(
            "intent://scan/#Intent",
            Some(&base),
            UrlHostPolicy::PublicOnly
        ),
        Err(EngineTuneValidationError::UnsafeUrlScheme)
    );
    assert_eq!(
        validate_safe_http_url("http://127.0.0.1/admin", None, UrlHostPolicy::PublicOnly),
        Err(EngineTuneValidationError::DisallowedHost)
    );
    assert_eq!(
        validate_safe_http_url("http://192.168.1.1/secret", None, UrlHostPolicy::PublicOnly),
        Err(EngineTuneValidationError::DisallowedHost)
    );
    assert!(validate_safe_http_url("/img/01.jpg", Some(&base), UrlHostPolicy::PublicOnly).is_ok());
}

struct PureCanvasTab;

#[async_trait::async_trait]
impl WebViewTab for PureCanvasTab {
    async fn eval_async(&self, _script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn eval_str(&self, script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if script.contains("dataset.rtx") {
            return Ok("d\t0\t800\t\nd\t1\t800\t\n".to_owned());
        }
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        Ok("<html><body><canvas class=\"reader-canvas\" width=\"800\" height=\"1200\"></canvas></body></html>".to_owned())
    }

    async fn close(&self) {}
}

struct PureCanvasBridge;

#[async_trait::async_trait]
impl WebViewBridge for PureCanvasBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _user_agent: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        Ok(Box::new(PureCanvasTab))
    }
}

#[tokio::test]
async fn canvas_never_adapts_via_to_data_url_and_reports_html_image_availability() {
    assert!(
        !EXTRACT_MEDIA_SCRIPT.contains("toDataURL"),
        "URL-to-manga media script must never call toDataURL to adapt canvas"
    );

    let canvas_only_html = r#"<html><body><canvas class="reader-canvas" width="900" height="1400"></canvas></body></html>"#;
    let info_no_html = detect_canvas_reading_area(canvas_only_html, 1, &[]);
    assert!(info_no_html.has_large_canvas);
    assert_eq!(info_no_html.canvas_count, 1);
    assert_eq!(info_no_html.html_image_count, 0);

    let mixed_html = r#"<html><body><canvas class="reader-canvas" width="900" height="1400"></canvas><img src="https://cdn.example.invalid/p1.jpg"></body></html>"#;
    let info_with_html = detect_canvas_reading_area(
        mixed_html,
        1,
        &["https://cdn.example.invalid/p1.jpg".to_owned()],
    );
    assert!(info_with_html.has_large_canvas);
    assert_eq!(info_with_html.html_image_count, 1);

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_test_canvas_no_adapt");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let err = download_single_chapter_with_policy(
        &client,
        "https://canvas.example.invalid/ch/1",
        &root.join("stage"),
        &root,
        &root,
        &PureCanvasBridge,
        Some(3),
        CanvasReadPolicy::AskUser,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect_err("large canvas must ask user instead of adapting");

    match err {
        UrlMangaError::CanvasProtected { signals, .. } => {
            let (canvas_cnt, html_cnt) = parse_canvas_signal_counts(&signals);
            assert!(canvas_cnt >= 2, "must report detected large canvases");
            assert_eq!(
                html_cnt, 0,
                "must report 0 html images so app reader option disables"
            );
        }
        other => panic!("expected CanvasProtected, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&root);
}

fn make_test_png(w: u32, h: u32) -> Vec<u8> {
    let img = RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([
            u8::try_from(x % 255).unwrap_or(0),
            u8::try_from(y % 255).unwrap_or(0),
            96,
        ])
    });
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)
        .expect("encode png");
    buf.into_inner()
}

fn story_sample(
    image_url: &str,
    selector: &str,
    general_selector: &str,
    ancestors: Vec<&str>,
    classes: Vec<&str>,
) -> PickedElementSample {
    PickedElementSample {
        target_key: "story_images".to_owned(),
        selector: selector.to_owned(),
        general_selector: general_selector.to_owned(),
        ancestor_selectors: ancestors.into_iter().map(str::to_owned).collect(),
        tag_name: "img".to_owned(),
        href: None,
        image_url: Some(image_url.to_owned()),
        text_preview: String::new(),
        width: 800,
        height: 1200,
        dom_path: general_selector.to_owned(),
        element_id: None,
        class_tokens: classes.into_iter().map(str::to_owned).collect(),
    }
}

#[test]
fn bug1_report_wrong_matches_normalized_url_or_full_path_requires_both_samples_and_rejects_bare_filename()
 {
    let url = Url::parse("https://reader.example.invalid/series/hero/ch-1").expect("url");
    let html = r#"<!doctype html>
<html><body>
  <div class="reading-detail">
    <div id="page_0" class="page-chapter"><img class="wp-page" data-src="https://cdn-static.example.invalid/media/ch1/001.jpg"></div>
    <div id="page_1" class="page-chapter"><img class="wp-page" data-src="https://cdn-static.example.invalid/media/ch1/002.jpg"></div>
    <div id="page_2" class="page-chapter"><img class="wp-page" data-src="https://cdn-static.example.invalid/media/ch1/003.jpg"></div>
  </div>
</body></html>"#;
    let baseline = extract_baseline_manga_snapshot(html, &url, StoppedEngine::MangaStaticHtml);

    let mirror_samples = vec![
        story_sample(
            "https://cdn-live.example.invalid/media/ch1/001.jpg?sig=aaa",
            "img.wp-page.lazyloaded",
            "#page_0 img.wp-page.lazyloaded",
            vec!["#page_0", "div.reading-detail"],
            vec!["wp-page", "lazyloaded", "ls-is-cached"],
        ),
        story_sample(
            "https://cdn-live.example.invalid/media/ch1/002.jpg?sig=bbb",
            "img.wp-page.lazyloaded",
            "#page_1 img.wp-page.lazyloaded",
            vec!["#page_1", "div.reading-detail"],
            vec!["wp-page", "lazyloaded", "ls-is-cached"],
        ),
    ];
    let res = search_manga_filter(
        html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &mirror_samples,
        &baseline,
    );
    assert!(
        res.matched,
        "full normalized path across CDN mirror with dynamic lazy classes must match both samples"
    );
    let win_sel = res
        .winning_rule
        .as_ref()
        .and_then(|r| r.selectors.get("story_images"))
        .cloned()
        .unwrap_or_default();
    assert!(
        !win_sel.contains("lazyloaded")
            && !win_sel.contains("ls-is-cached")
            && !win_sel.contains("#page_0")
            && !win_sel.contains("#page_1"),
        "winning selector must drop dynamic lazy classes and per-page ids, got {win_sel}"
    );

    let different_dir_same_filename = vec![
        story_sample(
            "https://cdn-live.example.invalid/other-comic/ch9/001.jpg",
            "img.wp-page",
            "div.reading-detail img.wp-page",
            vec!["div.reading-detail"],
            vec!["wp-page"],
        ),
        story_sample(
            "https://cdn-live.example.invalid/other-comic/ch9/002.jpg",
            "img.wp-page",
            "div.reading-detail img.wp-page",
            vec!["div.reading-detail"],
            vec!["wp-page"],
        ),
    ];
    let diff_dir_res = search_manga_filter(
        html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &different_dir_same_filename,
        &baseline,
    );
    assert!(
        !diff_dir_res.matched,
        "same bare filename under different path must NOT match"
    );

    let root_filename_html = r#"<!doctype html>
<html><body>
  <div class="reading-detail">
    <img class="wp-page" src="https://host-a.example.invalid/001.jpg">
    <img class="wp-page" src="https://host-a.example.invalid/002.jpg">
  </div>
</body></html>"#;
    let root_base =
        extract_baseline_manga_snapshot(root_filename_html, &url, StoppedEngine::MangaStaticHtml);
    let root_filename_samples = vec![
        story_sample(
            "https://host-b.example.invalid/001.jpg",
            "img.wp-page",
            "div.reading-detail img.wp-page",
            vec!["div.reading-detail"],
            vec!["wp-page"],
        ),
        story_sample(
            "https://host-b.example.invalid/002.jpg",
            "img.wp-page",
            "div.reading-detail img.wp-page",
            vec!["div.reading-detail"],
            vec!["wp-page"],
        ),
    ];
    let root_res = search_manga_filter(
        root_filename_html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &root_filename_samples,
        &root_base,
    );
    assert!(
        !root_res.matched,
        "bare single-segment filename path across different hosts must NOT match"
    );

    let only_one_hits = vec![
        story_sample(
            "https://cdn-live.example.invalid/media/ch1/001.jpg",
            "img.wp-page",
            "div.reading-detail img.wp-page",
            vec!["div.reading-detail"],
            vec!["wp-page"],
        ),
        story_sample(
            "https://cdn-live.example.invalid/media/ch1/999.jpg",
            "img.wp-page",
            "div.reading-detail img.wp-page",
            vec!["div.reading-detail"],
            vec!["wp-page"],
        ),
    ];
    let one_hit_res = search_manga_filter(
        html,
        &url,
        StoppedEngine::MangaStaticHtml,
        &only_one_hits,
        &baseline,
    );
    assert!(
        !one_hit_res.matched,
        "matching only 1 of 2 picked samples must fail"
    );
}

struct LateCanvasTab;

#[async_trait::async_trait]
impl WebViewTab for LateCanvasTab {
    async fn eval_async(&self, _script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn eval_str(&self, script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if script.contains("let cv=0,bl=0") {
            return Ok("2\t0".to_owned());
        }
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        Ok("<html><body><div class=\"reader-shell\"></div></body></html>".to_owned())
    }

    async fn close(&self) {}
}

struct LateCanvasBridge;

#[async_trait::async_trait]
impl WebViewBridge for LateCanvasBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _user_agent: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        Ok(Box::new(LateCanvasTab))
    }
}

#[tokio::test]
async fn bug2_wait_spa_filters_junk_images_and_detects_canvas_without_adaptation() {
    assert!(
        !WAIT_SPA.contains("toDataURL") && !EXTRACT_MEDIA_SCRIPT.contains("toDataURL"),
        "must never adapt canvas via toDataURL"
    );
    assert!(
        WAIT_SPA.contains("isBad") && WAIT_SPA.contains("p.tagName==='A'"),
        "WAIT_SPA must filter header/promo/link-wrapped cover images before returning img early"
    );

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_test_bug2_late_canvas");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let err = download_single_chapter_with_policy(
        &client,
        "https://canvas-spa.example.invalid/ch/1",
        &root.join("stage"),
        &root,
        &root,
        &LateCanvasBridge,
        Some(3),
        CanvasReadPolicy::AskUser,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect_err("late-detected canvas must return CanvasProtected");

    match err {
        UrlMangaError::CanvasProtected { signals, .. } => {
            let (canvas_cnt, html_cnt) = parse_canvas_signal_counts(&signals);
            assert_eq!(
                canvas_cnt, 2,
                "must preserve canvas count from fallback signal"
            );
            assert_eq!(html_cnt, 0, "must report 0 html images");
        }
        other => panic!("expected CanvasProtected, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&root);
}

struct CountingWebViewBridge {
    open_calls: Arc<AtomicUsize>,
    dom: String,
    collect_rows: String,
}

struct CountingWebViewTab {
    dom: String,
    collect_rows: String,
}

#[async_trait::async_trait]
impl WebViewTab for CountingWebViewTab {
    async fn eval_async(&self, _script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn eval_str(&self, script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if script.contains("dataset.rtx") {
            return Ok(self.collect_rows.clone());
        }
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        Ok(self.dom.clone())
    }

    async fn close(&self) {}
}

#[async_trait::async_trait]
impl WebViewBridge for CountingWebViewBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _user_agent: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        self.open_calls.fetch_add(1, Ordering::AcqRel);
        Ok(Box::new(CountingWebViewTab {
            dom: self.dom.clone(),
            collect_rows: self.collect_rows.clone(),
        }))
    }
}

#[tokio::test]
async fn bug3_expansion_failure_keeps_baseline_reports_count_and_stays_on_layer0() {
    let png = Arc::new(make_test_png(320, 420));
    let png_h = Arc::clone(&png);
    let srv = MockServer::start(move |req| {
        if req.path == "/ch/1" {
            let body = r#"<!doctype html>
<html><body>
  <main class="reader-wrap">
    <img class="page-img" src="/img/01.png" width="320" height="420">
    <img class="page-img" src="/img/02.png" width="320" height="420">
  </main>
  <aside class="bonus-strip">
    <img class="extra-img" src="/extra/ok1.png" width="320" height="420">
    <img class="extra-img" src="/extra/broken1.png" width="320" height="420">
    <img class="extra-img" src="/extra/broken2.png" width="320" height="420">
  </aside>
</body></html>"#;
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: body.as_bytes().to_vec(),
            };
        }
        if req.path.starts_with("/img/") || req.path == "/extra/ok1.png" {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        MockResponse {
            status: 404,
            headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
            body: b"not found".to_vec(),
        }
    })
    .await;

    let open_calls = Arc::new(AtomicUsize::new(0));
    let bridge = CountingWebViewBridge {
        open_calls: Arc::clone(&open_calls),
        dom: String::new(),
        collect_rows: String::new(),
    };
    let chapter_url = srv.url("/ch/1");
    let mut rule = DomainEngineRule::default_for(
        normalize_rule_domain(chapter_url.as_str()),
        EngineKind::Manga,
        StoppedEngine::MangaStaticHtml,
    );
    rule.apply_confirmed_level(40, 1000);

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_test_bug3_expansion_keep_baseline");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let outcome = download_single_chapter_with_report(
        &client,
        chapter_url.as_str(),
        &root.join("stage"),
        &root,
        &root,
        &bridge,
        Some(0),
        CanvasReadPolicy::AskUser,
        Some(&rule),
        &cancel,
        |_, _| {},
    )
    .await
    .expect("baseline images must still succeed when expansion images fail");

    assert_eq!(
        outcome.layer, 0,
        "must stay on layer 0 and not fall back to layer 3"
    );
    assert_eq!(
        open_calls.load(Ordering::Acquire),
        0,
        "webview fallback must not run when layer 0 baseline succeeds"
    );
    assert_eq!(
        outcome.saved_pages, 3,
        "2 baseline pages plus 1 valid expansion page must be saved"
    );
    assert_eq!(
        outcome.failed_expansion_images, 2,
        "must report exact count of failed expansion images instead of dropping silently"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn bug3_layer3_applies_saved_domain_rule_and_isolates_expansion_failures() {
    let png = Arc::new(make_test_png(320, 420));
    let png_h = Arc::clone(&png);
    let srv = MockServer::start(move |req| {
        if req.path.starts_with("/l3/ok") {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        MockResponse {
            status: 500,
            headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
            body: b"server error".to_vec(),
        }
    })
    .await;

    let chapter_url = srv.url("/spa/ch-1");
    let p1 = srv.url("/l3/ok1.png");
    let p2 = srv.url("/l3/ok2.png");
    let bad = srv.url("/l3/broken.png");
    let dom = format!(
        r#"<!doctype html><html><body>
  <section class="custom-pages">
    <img src="{p1}">
    <img src="{p2}">
  </section>
  <aside class="bonus-extra">
    <img src="{bad}">
  </aside>
</body></html>"#
    );
    let collect_rows = format!("u\t0\t800\t{p1}\nu\t1\t800\t{p2}\n");

    let open_calls = Arc::new(AtomicUsize::new(0));
    let bridge = CountingWebViewBridge {
        open_calls: Arc::clone(&open_calls),
        dom,
        collect_rows,
    };

    let mut rule = DomainEngineRule::default_for(
        normalize_rule_domain(chapter_url.as_str()),
        EngineKind::Manga,
        StoppedEngine::MangaWebViewDom,
    );
    rule.apply_confirmed_filter(
        SavedFilterRule {
            filter_name: "custom_l3".to_owned(),
            selectors: BTreeMap::from([(
                "story_images".to_owned(),
                "section.custom-pages img".to_owned(),
            )]),
            exclude_selectors: Vec::new(),
            min_image_edge: None,
            allow_outside_main: false,
        },
        1000,
    );
    rule.apply_confirmed_level(40, 1001);

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_test_bug3_layer3_domain_rule");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let outcome = download_single_chapter_with_report(
        &client,
        chapter_url.as_str(),
        &root.join("stage"),
        &root,
        &root,
        &bridge,
        Some(3),
        CanvasReadPolicy::AskUser,
        Some(&rule),
        &cancel,
        |_, _| {},
    )
    .await
    .expect("layer 3 with saved domain rule must keep baseline and report failed expansion");

    assert_eq!(outcome.layer, 3);
    assert_eq!(open_calls.load(Ordering::Acquire), 1);
    assert_eq!(
        outcome.saved_pages, 2,
        "must save 2 baseline pages even below MIN_PAGE_COUNT=3"
    );
    assert_eq!(
        outcome.failed_expansion_images, 1,
        "must report 1 failed layer-3 expansion image"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn chapter_tune_levels_0_plus_minus_1_40_dedup_decimals_side_stories_preview_and_undo() {
    let url = Url::parse("https://reader.example.invalid/manga/hero-quest").expect("url");
    let mut main_links = String::new();
    for i in 1..=12 {
        main_links.push_str(&format!(
            r#"<li><a href="/manga/hero-quest/chap-{i}">Chapter {i}</a></li>"#
        ));
    }
    main_links.push_str(
        r#"<li><a href="/manga/hero-quest/chap-10-5">Chapter 10.5</a></li>
           <li><a href="/manga/hero-quest/chap-10-5">Chapter 10.5</a></li>
           <li><a href="/manga/hero-quest/ngoai-truyen-1">Ngoại truyện 1</a></li>"#,
    );
    let mut extra_links = String::new();
    for i in 45..=56 {
        extra_links.push_str(&format!(
            r#"<div class="archive-more"><a href="/read/hero-archive/chap-{i}">Chap {i}</a></div>"#
        ));
    }
    let html = format!(
        r#"<!doctype html>
<html><body>
  <main class="chapter-list"><ul>{main_links}</ul></main>
  <section class="more-block">
    {extra_links}
    <a href="https://other.example.invalid/manga/hero-quest/chap-99">Chapter 99</a>
    <a href="/login?next=/manga/hero-quest/chap-100">Đăng nhập để đọc Chapter 100</a>
    <a href="/vip/buy/chap-101">VIP trả phí Chapter 101</a>
  </section>
  <aside class="sidebar recommend-list">
    <a href="/manga/other-comic/chap-88">Chapter 88</a>
    <a href="/manga/latest-story/chap-90">Chapter 90</a>
  </aside>
</body></html>"#
    );

    let baseline_with_stray = vec![
        FoundChapter {
            url: "https://reader.example.invalid/manga/hero-quest/chap-1".to_owned(),
            display_name: "Chapter 1".to_owned(),
            chapter_num: Some(1.0),
        },
        FoundChapter {
            url: "https://reader.example.invalid/manga/hero-quest/chap-10-5".to_owned(),
            display_name: "Chapter 10.5".to_owned(),
            chapter_num: Some(10.5),
        },
        FoundChapter {
            url: "https://reader.example.invalid/manga/hero-quest/chap-10-5/".to_owned(),
            display_name: "Chapter 10.5".to_owned(),
            chapter_num: Some(10.5),
        },
        FoundChapter {
            url: "https://reader.example.invalid/manga/hero-quest/ngoai-truyen-1".to_owned(),
            display_name: "Ngoại truyện 1".to_owned(),
            chapter_num: None,
        },
        FoundChapter {
            url: "https://reader.example.invalid/manga/other-comic/chap-88".to_owned(),
            display_name: "Chapter 88".to_owned(),
            chapter_num: Some(88.0),
        },
        FoundChapter {
            url: "https://reader.example.invalid/manga/latest-story/chap-90".to_owned(),
            display_name: "Chapter 90".to_owned(),
            chapter_num: Some(90.0),
        },
    ];

    let pool = build_chapter_level_pool(&html, &url, &baseline_with_stray, &[]);
    let at_zero = apply_chapter_level(&pool, 0);
    assert_eq!(
        at_zero.len(),
        5,
        "level 0 deduplicates exact trailing-slash duplicate"
    );
    assert!(
        at_zero.iter().any(|c| c.chapter_num == Some(10.5)),
        "must preserve decimal chapter 10.5"
    );
    assert!(
        at_zero
            .iter()
            .any(|c| c.display_name.contains("Ngoại truyện")),
        "must preserve side story"
    );

    let at_minus_1 = apply_chapter_level(&pool, -1);
    assert_eq!(at_minus_1.len(), 4, "-1 drops 1 stray chapter");
    assert!(
        !at_minus_1
            .iter()
            .any(|c| c.url.contains("/latest-story/") && c.url.contains("/other-comic/")),
        "stray chapter dropped first"
    );
    assert!(
        at_minus_1
            .iter()
            .any(|c| c.url.contains("/hero-quest/chap-1")),
        "real chapter kept at -1"
    );

    let at_minus_40 = apply_chapter_level(&pool, -40);
    assert!(
        at_minus_40.len() < at_minus_1.len(),
        "-40 narrows further than -1"
    );

    let at_plus_1 = apply_chapter_level(&pool, 1);
    let at_plus_40 = apply_chapter_level(&pool, 40);
    assert!(at_plus_1.len() >= at_zero.len(), "+1 must not shrink");
    assert!(
        at_plus_40.len() > at_zero.len(),
        "+40 must recover relaxed same-domain chapters"
    );
    assert!(
        !at_plus_40
            .iter()
            .any(|c| c.url.contains("other.example.invalid")),
        "cross-domain links must never be added"
    );
    assert!(
        !at_plus_40
            .iter()
            .any(|c| c.url.contains("/login") || c.url.contains("/vip/")),
        "login and paid links must never be added"
    );

    let range_added: Vec<FoundChapter> = (45..=56)
        .map(|n| FoundChapter {
            url: format!("https://reader.example.invalid/manga/hero-quest/chap-{n}"),
            display_name: format!("Chapter {n}"),
            chapter_num: Some(f64::from(n)),
        })
        .collect();
    let mut after_with_range = at_zero.clone();
    after_with_range.extend(range_added);
    let diff = compute_chapter_list_preview_diff(&at_zero, &after_with_range);
    assert!(diff.has_changes);
    assert!(
        diff.image_changes.is_empty(),
        "chapter preview must be text-only with no images"
    );
    assert_eq!(diff.added_count, 12);
    assert_eq!(diff.removed_count, 0);
    assert!(
        diff.text_changes.iter().any(|tc| tc.field_key == "added"
            && tc.after.contains("+12:")
            && tc.after.contains("45–56")),
        "expected '+12: Chap 45–56' summary, got {:?}",
        diff.text_changes
    );

    let mut ch_rule = DomainEngineRule::default_for(
        normalize_rule_domain(url.as_str()),
        EngineKind::Chapter,
        StoppedEngine::ChapterStaticHtml,
    );
    assert_eq!(
        EngineKind::from_storage_str("chapter"),
        Some(EngineKind::Chapter)
    );
    assert_eq!(ch_rule.kind.as_storage_str(), "chapter");
    ch_rule.apply_confirmed_level(12, 100);
    assert_eq!(ch_rule.active_level, 12);
    assert_eq!(ch_rule.undo_level, Some(0));
    assert_eq!(ch_rule.apply_undo_level(101), Some(0));
    assert_eq!(
        ch_rule.apply_undo_level(102),
        None,
        "undo works once until next confirm"
    );
}

struct ExpandClickTab {
    clicked: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl WebViewTab for ExpandClickTab {
    async fn eval_async(&self, script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        if script.contains("xem\\s+thêm") {
            self.clicked.fetch_add(1, Ordering::AcqRel);
        }
        Ok(())
    }

    async fn eval_str(&self, _script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        if self.clicked.load(Ordering::Acquire) > 0 {
            Ok(r#"<html><body><ul class="chapters">
                <li><a href="/manga/demo/chap-1">Chapter 1</a></li>
                <li><a href="/manga/demo/chap-2">Chapter 2</a></li>
                <li><a href="/manga/demo/chap-3">Chapter 3</a></li>
                <li><a href="/manga/demo/chap-3-5">Chapter 3.5</a></li>
                <li><a href="/manga/demo/ngoai-truyen">Ngoại truyện</a></li>
            </ul></body></html>"#
                .to_owned())
        } else {
            Ok(r#"<html><body><ul class="chapters">
                <li><a href="/manga/demo/chap-1">Chapter 1</a></li>
                <li><a href="/manga/demo/chap-2">Chapter 2</a></li>
            </ul><button>Xem thêm</button></body></html>"#
                .to_owned())
        }
    }

    async fn close(&self) {}
}

struct ExpandClickBridge {
    clicked: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl WebViewBridge for ExpandClickBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _ua: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        Ok(Box::new(ExpandClickTab {
            clicked: Arc::clone(&self.clicked),
        }))
    }
}

#[tokio::test]
async fn chapter_tune_expand_js_blocks_auth_paid_and_pagination_is_bounded_and_cancellable() {
    let expand_js = build_chapter_expand_click_js(6);
    assert!(
        expand_js.contains("trả") && expand_js.contains("vip") && expand_js.contains("login"),
        "expand click script must explicitly skip login and paid buttons"
    );
    assert!(
        expand_js.contains("location.host"),
        "expand click script must stay on same host"
    );
    assert!(
        expand_js.contains("scrollLists")
            && expand_js.contains("続きを見る")
            && expand_js.contains("すべて見る")
            && expand_js.contains("__rtmagaCapJson"),
        "expand click script must scroll containers/window, include JP/SPA expand buttons, and track captured JSON growth"
    );

    let page_hits = Arc::new(AtomicUsize::new(0));
    let hits_h = Arc::clone(&page_hits);
    let srv = MockServer::start(move |req| {
        hits_h.fetch_add(1, Ordering::AcqRel);
        if req.path == "/series/demo" && req.query.is_none() {
            let body = r#"<!doctype html><html><body>
              <ul class="chaps">
                <li><a href="/series/demo/ch-1">Chapter 1</a></li>
                <li><a href="/series/demo/ch-2">Chapter 2</a></li>
              </ul>
              <nav class="pager">
                <a href="/series/demo?page=2">2</a>
                <a href="/series/demo?page=3">3</a>
                <a href="https://evil.example.invalid/series/demo?page=9">Evil</a>
                <a href="/login?page=4">Login</a>
              </nav>
            </body></html>"#;
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: body.as_bytes().to_vec(),
            };
        }
        if req.query.as_deref() == Some("page=2") {
            let body = r#"<!doctype html><html><body>
              <ul class="chaps">
                <li><a href="/series/demo/ch-3">Chapter 3</a></li>
                <li><a href="/series/demo/ch-3-5">Chapter 3.5</a></li>
              </ul>
              <nav class="pager"><a href="/series/demo?page=3" rel="next">Next</a></nav>
            </body></html>"#;
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: body.as_bytes().to_vec(),
            };
        }
        if req.query.as_deref() == Some("page=3") {
            let body = r#"<!doctype html><html><body>
              <ul class="chaps">
                <li><a href="/series/demo/ch-3">Chapter 3</a></li>
              </ul>
              <nav class="pager"><a href="/series/demo?page=4" rel="next">Next</a></nav>
            </body></html>"#;
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: body.as_bytes().to_vec(),
            };
        }
        MockResponse {
            status: 404,
            headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
            body: b"not found".to_vec(),
        }
    })
    .await;

    let series_url = srv.url("/series/demo");
    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let page1_html = reqwest::get(series_url.as_str())
        .await
        .expect("get p1")
        .text()
        .await
        .expect("text p1");
    let base_chaps = extract_chapter_list(&scraper::Html::parse_document(&page1_html), &series_url);
    assert_eq!(base_chaps.len(), 2);

    let expanded = collect_expanded_chapters_static(
        &client,
        &series_url,
        &page1_html,
        &base_chaps,
        40,
        &cancel,
    )
    .await;
    assert!(
        expanded.iter().any(|c| c.chapter_num == Some(3.0))
            && expanded.iter().any(|c| c.chapter_num == Some(3.5)),
        "must discover page 2 chapters including decimal 3.5"
    );
    assert!(
        page_hits.load(Ordering::Acquire) <= 4,
        "must stop immediately when page 3 adds zero new chapters instead of fetching page 4"
    );

    let hits_before_cancel = page_hits.load(Ordering::Acquire);
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let aborted = collect_expanded_chapters_static(
        &client,
        &series_url,
        &page1_html,
        &base_chaps,
        40,
        &cancelled,
    )
    .await;
    assert!(
        aborted.is_empty(),
        "force-stopped pagination must return empty extras"
    );
    assert_eq!(
        page_hits.load(Ordering::Acquire),
        hits_before_cancel,
        "cancelled pagination must make zero HTTP calls"
    );

    let clicked = Arc::new(AtomicUsize::new(0));
    let bridge = ExpandClickBridge {
        clicked: Arc::clone(&clicked),
    };
    let wv_url = Url::parse("https://spa.example.invalid/manga/demo").expect("url");
    let (dom, origin, extras) = mangacore::url_manga::meta::collect_expanded_chapters_webview(
        Some(&client),
        &wv_url,
        &bridge,
        mangacore::url_manga::UA,
        15,
        &cancel,
    )
    .await
    .expect("webview expand ok");
    assert_eq!(
        clicked.load(Ordering::Acquire),
        1,
        "must trigger load-more click script"
    );
    assert_eq!(
        origin.len(),
        2,
        "origin snapshot must be captured before clicking Xem them"
    );
    let wv_pool = build_chapter_level_pool(&dom, &wv_url, &origin, &extras);
    let wv_before = apply_chapter_level(&wv_pool, 0);
    let wv_after = apply_chapter_level(&wv_pool, 15);
    assert_eq!(wv_before.len(), 2);
    assert_eq!(
        wv_after.len(),
        5,
        "level +15 must include newly revealed chapters after Xem them"
    );
    let wv_diff = compute_chapter_list_preview_diff(&wv_before, &wv_after);
    assert_eq!(wv_diff.added_count, 3);
    assert_eq!(wv_diff.removed_count, 0);

    let next_data_html = r#"<html><body>
        <script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"chapters":[
            {"slug":"/manga/demo/chap-1","title":"Chapter 1","number":1},
            {"slug":"/manga/demo/chap-2-5","title":"Chapter 2.5","number":2.5}
        ]}}}</script>
    </body></html>"#;
    let from_json =
        mangacore::url_manga::meta::extract_chapter_list_from_html(next_data_html, &wv_url);
    assert!(
        from_json.len() >= 2,
        "extract_chapter_list_from_html must also include embedded JSON chapters"
    );
}

struct PinnedLayer3Tab {
    imgs: Vec<String>,
}

#[async_trait::async_trait]
impl WebViewTab for PinnedLayer3Tab {
    async fn eval_async(&self, _script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn eval_str(&self, script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if script.contains("location.href") {
            return Ok(String::new());
        }
        if script.contains("__rtmagaCapJson") {
            return Ok("[]".to_owned());
        }
        if script.contains("document.querySelectorAll('canvas')") {
            return Ok("0\t0".to_owned());
        }
        if script.contains("dataset.rtx") {
            let mut out = String::new();
            for (i, u) in self.imgs.iter().enumerate() {
                out.push_str(&format!("u\t{i}\t800\t{u}\n"));
            }
            return Ok(out);
        }
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        let mut tags = String::new();
        for u in &self.imgs {
            tags.push_str(&format!(r#"<img src="{u}">"#));
        }
        Ok(format!(
            r#"<html><body><div class="reader">{tags}</div></body></html>"#
        ))
    }

    async fn close(&self) {}
}

struct PinnedLayer3Bridge {
    opens: Arc<AtomicUsize>,
    imgs: Vec<String>,
}

#[async_trait::async_trait]
impl WebViewBridge for PinnedLayer3Bridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _ua: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        self.opens.fetch_add(1, Ordering::AcqRel);
        Ok(Box::new(PinnedLayer3Tab {
            imgs: self.imgs.clone(),
        }))
    }
}

#[tokio::test]
async fn pinned_layer_only_skips_other_layers_for_saved_manga() {
    let png = make_test_png(320, 480);
    let png_h = png.clone();
    let html_hits = Arc::new(AtomicUsize::new(0));
    let html_hits_h = Arc::clone(&html_hits);

    let srv = MockServer::start(move |req| {
        if req.path == "/ch/pinned-web" {
            html_hits_h.fetch_add(1, Ordering::AcqRel);
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: b"<html><body><p>no static imgs</p></body></html>".to_vec(),
            };
        }
        if req.path == "/ch/pinned-layer0-empty" {
            html_hits_h.fetch_add(1, Ordering::AcqRel);
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: b"<html><body><script>var hidden = 'https://cdn.example.invalid/raw/001.png';</script></body></html>".to_vec(),
            };
        }
        if req.path.starts_with("/img/") {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: png_h.clone(),
            };
        }
        MockResponse {
            status: 404,
            headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
            body: b"not found".to_vec(),
        }
    })
    .await;

    let imgs = vec![
        srv.url("/img/001.png").to_string(),
        srv.url("/img/002.png").to_string(),
        srv.url("/img/003.png").to_string(),
    ];
    let wv_opens = Arc::new(AtomicUsize::new(0));
    let bridge = PinnedLayer3Bridge {
        opens: Arc::clone(&wv_opens),
        imgs,
    };
    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_test_pinned_layer_only");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let ch_web_url = srv.url("/ch/pinned-web");
    let out = download_single_chapter_with_pin_mode(
        &client,
        ch_web_url.as_str(),
        &root.join("stage_l3"),
        &root,
        &root,
        &bridge,
        LayerPinMode::PinnedOnly(3),
        CanvasReadPolicy::AskUser,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("pinned layer 3 succeeds directly");
    assert_eq!(out.layer, 3);
    assert_eq!(out.saved_pages, 3);
    assert_eq!(
        html_hits.load(Ordering::Acquire),
        0,
        "PinnedOnly(3) must skip static HTTP HTML fetch completely"
    );
    assert_eq!(wv_opens.load(Ordering::Acquire), 1);

    let wv_before_l0 = wv_opens.load(Ordering::Acquire);
    let ch_l0_url = srv.url("/ch/pinned-layer0-empty");
    let err = download_single_chapter_with_pin_mode(
        &client,
        ch_l0_url.as_str(),
        &root.join("stage_l0"),
        &root,
        &root,
        &bridge,
        LayerPinMode::PinnedOnly(0),
        CanvasReadPolicy::AskUser,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect_err("PinnedOnly(0) must not fall through to layer 1/2/3 when layer 0 has no images");
    assert!(matches!(err, UrlMangaError::NoImages(_)));
    assert_eq!(
        wv_opens.load(Ordering::Acquire),
        wv_before_l0,
        "PinnedOnly(0) must never invoke WebView layer 3"
    );

    let _ = std::fs::remove_dir_all(&root);
}

struct ApiPaginatedTab {
    cap_json: String,
}

#[async_trait::async_trait]
impl WebViewTab for ApiPaginatedTab {
    async fn eval_async(&self, _script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn eval_str(&self, script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if script.contains("__rtmagaCapJson") {
            return Ok(self.cap_json.clone());
        }
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        Ok(r#"<html><body><div id="app"></div></body></html>"#.to_owned())
    }

    async fn close(&self) {}
}

struct ApiPaginatedBridge {
    cap_json: String,
}

#[async_trait::async_trait]
impl WebViewBridge for ApiPaginatedBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _ua: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        Ok(Box::new(ApiPaginatedTab {
            cap_json: self.cap_json.clone(),
        }))
    }
}

#[tokio::test]
async fn webview_chapter_expand_paginates_captured_json_api_next_url() {
    let srv = MockServer::start(move |req| {
        if req.path == "/api/app/works/10410/episodes/v2" && req.query.as_deref() == Some("page=2")
        {
            let body = serde_json::json!({
                "data": {
                    "episodes": [
                        {
                            "state": "readable",
                            "episode": {
                                "id": 1003,
                                "numbering_title": "第3話",
                                "viewer_path": "/viewer/stories/1003",
                                "state": "readable"
                            }
                        },
                        {
                            "state": "readable",
                            "episode": {
                                "id": 1004,
                                "numbering_title": "第4話",
                                "viewer_path": "/viewer/stories/1004",
                                "state": "readable"
                            }
                        }
                    ]
                }
            })
            .to_string();
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                body: body.into_bytes(),
            };
        }
        MockResponse {
            status: 404,
            headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
            body: b"not found".to_vec(),
        }
    })
    .await;

    let series_url = srv.url("/works/10410");
    let seed_api = srv.url("/api/app/works/10410/episodes/v2?page=1");
    let next_api = srv.url("/api/app/works/10410/episodes/v2?page=2");
    let page1_body = serde_json::json!({
        "data": {
            "next_url": next_api.as_str(),
            "episodes": [
                {
                    "state": "readable",
                    "episode": {
                        "id": 1001,
                        "numbering_title": "第1話",
                        "viewer_path": "/viewer/stories/1001",
                        "state": "readable"
                    }
                },
                {
                    "state": "readable",
                    "episode": {
                        "id": 1002,
                        "numbering_title": "第2話",
                        "viewer_path": "/viewer/stories/1002",
                        "state": "readable"
                    }
                }
            ]
        }
    })
    .to_string();
    let cap_json = serde_json::json!([{
        "url": seed_api.as_str(),
        "body": page1_body
    }])
    .to_string();

    let bridge = ApiPaginatedBridge { cap_json };
    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let (_dom, origin, extras) = mangacore::url_manga::meta::collect_expanded_chapters_webview(
        Some(&client),
        &series_url,
        &bridge,
        mangacore::url_manga::UA,
        25,
        &cancel,
    )
    .await
    .expect("webview api pagination ok");

    assert_eq!(origin.len(), 2, "origin must keep page 1 episodes");
    assert!(
        extras
            .iter()
            .any(|c| c.url.ends_with("/viewer/stories/1003"))
            && extras
                .iter()
                .any(|c| c.url.ends_with("/viewer/stories/1004")),
        "extras must paginate captured JSON next_url to recover page 2 episodes, got {extras:?}"
    );
}

struct CorsStormTab {
    imgs: Vec<String>,
    fetch_calls: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl WebViewTab for CorsStormTab {
    async fn eval_async(&self, _script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn eval_str(&self, script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if script.contains("location.href") {
            return Ok(String::new());
        }
        if script.contains("__rtmagaCapJson") {
            return Ok("[]".to_owned());
        }
        if script.contains("document.querySelectorAll('canvas')") {
            return Ok("0\t0".to_owned());
        }
        if script.contains("dataset.rtx") {
            let mut out = String::new();
            for (i, u) in self.imgs.iter().enumerate() {
                out.push_str(&format!("u\t{i}\t800\t{u}\n"));
            }
            return Ok(out);
        }
        if script.contains("credentials:'include'") {
            self.fetch_calls.fetch_add(1, Ordering::AcqRel);
            return Ok("ERR:CORS".to_owned());
        }
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        let mut tags = String::new();
        for u in &self.imgs {
            tags.push_str(&format!(r#"<img src="{u}">"#));
        }
        Ok(format!("<html><body><div>{tags}</div></body></html>"))
    }

    async fn close(&self) {}
}

struct CorsStormBridge {
    imgs: Vec<String>,
    fetch_calls: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl WebViewBridge for CorsStormBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _ua: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        Ok(Box::new(CorsStormTab {
            imgs: self.imgs.clone(),
            fetch_calls: Arc::clone(&self.fetch_calls),
        }))
    }
}

#[tokio::test]
async fn bug1_chapter_tune_rejects_sibling_series_and_webview_fetch_short_circuits_cors() {
    let series_url = Url::parse("https://reader.example.invalid/works/8657").expect("url");
    let dom = r#"<html><body>
        <main>
            <div class="episodes">
                <a href="/viewer/stories/1001">Episode 1</a>
                <a href="/viewer/stories/1002">Episode 2</a>
                <a href="/viewer/stories/1003">Episode 3</a>
            </div>
            <section class="more-works">
                <a href="/works/9007">Other Series 第1話無料</a>
                <a href="/works/11421">Another Comic Ch. 12</a>
                <a href="/magazines/244">Magazine Ch. 244</a>
                <a href="/authors/55">Author 55 Extra</a>
            </section>
        </main>
    </body></html>"#;
    let baseline = vec![
        FoundChapter {
            url: "https://reader.example.invalid/viewer/stories/1001".to_owned(),
            display_name: "Episode 1".to_owned(),
            chapter_num: Some(1.0),
        },
        FoundChapter {
            url: "https://reader.example.invalid/viewer/stories/1002".to_owned(),
            display_name: "Episode 2".to_owned(),
            chapter_num: Some(2.0),
        },
    ];
    let pool = build_chapter_level_pool(dom, &series_url, &baseline, &[]);
    let expanded = apply_chapter_level(&pool, 40);
    assert!(
        expanded
            .iter()
            .any(|c| c.url.ends_with("/viewer/stories/1003")),
        "must keep legitimate episode link"
    );
    assert!(
        expanded.iter().all(|c| !c.url.contains("/works/9007")
            && !c.url.contains("/works/11421")
            && !c.url.contains("/magazines/244")
            && !c.url.contains("/authors/55")),
        "level +40 must never pull sibling series or magazine/author links as chapters: {expanded:?}"
    );

    assert!(
        mangacore::url_manga::FETCH_IMG_B64.contains("credentials:'omit'"),
        "FETCH_IMG_B64 must fallback to credentials:'omit' when ACAO:* blocks credentials:'include'"
    );
    assert!(
        mangacore::url_manga::FETCH_IMG_B64.contains("ERR:CORS"),
        "FETCH_IMG_B64 must signal CORS failure so capture_webview_images can circuit-break"
    );

    let srv = MockServer::start(move |_req| MockResponse {
        status: 403,
        headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
        body: b"blocked".to_vec(),
    })
    .await;
    let imgs: Vec<String> = (1..=20)
        .map(|i| srv.url(&format!("/img/page_{i:02}.jpg")).to_string())
        .collect();
    let fetch_calls = Arc::new(AtomicUsize::new(0));
    let bridge = CorsStormBridge {
        imgs,
        fetch_calls: Arc::clone(&fetch_calls),
    };
    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let root = std::env::temp_dir().join("rtmaga_test_bug1_cors_circuit_breaker");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let ch_url = srv.url("/ch/1");
    let _ = download_single_chapter_with_pin_mode(
        &client,
        ch_url.as_str(),
        &root.join("stage"),
        &root,
        &root,
        &bridge,
        LayerPinMode::PinnedOnly(3),
        CanvasReadPolicy::AskUser,
        None,
        &cancel,
        |_, _| {},
    )
    .await;
    let calls = fetch_calls.load(Ordering::Acquire);
    assert!(
        calls <= 6,
        "CORS circuit breaker must stop calling FETCH_IMG_B64 per host after 3 consecutive failures, got {calls} calls"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bug2_spa_chapter_tab_and_select_option_expand_in_chapter_tune() {
    let click_js = build_chapter_expand_click_js(6);
    assert!(
        click_js.contains("WeakSet")
            && click_js.contains("chapter\\s+list")
            && click_js.contains("option[value]"),
        "build_chapter_expand_click_js must track clicked elements, support Chapter List/count tabs, and inspect option[value] state"
    );

    let series_url = Url::parse("https://spa.example.invalid/manga/cyber-blade").expect("url");
    let dom = r#"<html><body>
        <main>
            <div class="chapter-picker">
                <select name="chapters">
                    <option value="/manga/cyber-blade/chapter-1">Chapter 1</option>
                    <option value="/manga/cyber-blade/chapter-2">Chapter 2</option>
                    <option value="/manga/cyber-blade/chapter-3">Chapter 3</option>
                </select>
                <div class="spa-row" data-href="/manga/cyber-blade/chapter-4">Chapter 4</div>
                <div class="spa-row" data-chapter-href="/manga/cyber-blade/chapter-4-5">Chapter 4.5</div>
            </div>
        </main>
    </body></html>"#;
    let baseline = vec![FoundChapter {
        url: "https://spa.example.invalid/manga/cyber-blade/chapter-1".to_owned(),
        display_name: "Chapter 1".to_owned(),
        chapter_num: Some(1.0),
    }];
    let pool = build_chapter_level_pool(dom, &series_url, &baseline, &[]);
    let expanded = apply_chapter_level(&pool, 40);
    assert!(
        expanded.iter().any(|c| c.chapter_num == Some(2.0))
            && expanded.iter().any(|c| c.chapter_num == Some(3.0))
            && expanded.iter().any(|c| c.chapter_num == Some(4.0))
            && expanded.iter().any(|c| c.chapter_num == Some(4.5)),
        "chapter tune +40 must discover select option and non-anchor data-href/data-chapter-href chapters: {expanded:?}"
    );
}
