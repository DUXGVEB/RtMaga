//! Integration tests for CMS structure detection, 18+/gallery extraction, tag parsing,
//! adult-signal classification, dynamic filter discovery, universal pagination, and mirror matching.

use std::collections::BTreeMap;

use mangacore::{
    CatalogEntry, CatalogFilterQuery, CmsKind, SiteFilterSchema, UnhandledFilterMask,
    UpdatedWithinFilter, UserQueryKind, apply_page_to_template, classify_user_input,
    detect_cms_from_html, extract_generic_filter_schema, extract_universal_pagination,
    filter_entries_client_side, normalize_source_root,
    parse::gallery::{parse_gallery_chapter, parse_gallery_manga, promote_thumbnail_to_fullsize},
    parse::meta::{detect_adult_signals, extract_creators, extract_tags_and_genres},
    rewrite_domain_override, within_edit_ratio,
};
use scraper::Html;
use url::Url;

#[test]
fn detects_cms_structures_and_adult_signals_from_synthetic_dom() {
    let madara_html = r#"
    <html>
      <head>
        <title>Alpha Comics</title>
        <meta name="rating" content="adult" />
        <link rel="stylesheet" href="/wp-content/themes/madara/style.css" />
      </head>
      <body>
        <div class="page-item-detail manga">
          <div class="item-summary">
            <h3 class="h5"><a href="/manga/night-express/">Night Express</a></h3>
          </div>
        </div>
        <div class="page-item-detail manga">
          <div class="item-summary">
            <h3 class="h5"><a href="/manga/sky-lantern/">Sky Lantern</a></h3>
          </div>
        </div>
      </body>
    </html>"#;
    let doc = Html::parse_document(madara_html);
    assert_eq!(
        detect_cms_from_html(&doc, madara_html),
        Some(CmsKind::Madara)
    );
    let url = Url::parse("https://alpha-comics.example/").unwrap();
    assert!(detect_adult_signals(&url, madara_html, &[], &[]));

    let themesia_html = r#"
    <html>
      <head><link rel="stylesheet" href="/wp-content/themes/mangareader/css/app.css" /></head>
      <body>
        <div class="listupd">
          <div class="bsx"><a href="/series/one/">One</a></div>
          <div class="bsx"><a href="/series/two/">Two</a></div>
        </div>
      </body>
    </html>"#;
    let t_doc = Html::parse_document(themesia_html);
    assert_eq!(
        detect_cms_from_html(&t_doc, themesia_html),
        Some(CmsKind::MangaThemesia)
    );
    assert!(!detect_adult_signals(&url, themesia_html, &[], &[]));
}

#[test]
fn extracts_tags_with_counts_stripped_and_parses_single_work_gallery() {
    let gallery_html = r#"
    <html>
      <head><title>Moonlit Sketchbook</title></head>
      <body>
        <h1>Moonlit Sketchbook</h1>
        <div class="summary_image"><img src="https://cdn.gallery-archive.example/g/42/cover.jpg" /></div>
        <div class="tag-container">
          <span class="tags">
            <a class="tag" href="/tag/doujinshi/"><span class="name">doujinshi (12,450)</span></a>
            <a class="tag" href="/tag/full-color/"><span class="name">full color (890)</span></a>
            <a class="tag" href="/parody/original/"><span class="name">original (9,001)</span></a>
          </span>
          <a href="/artist/studio-sun/"><span class="name">Studio Sun</span></a>
        </div>
        <div id="thumbnail-container">
          <a href="/g/42/1/"><img data-src="https://cdn.gallery-archive.example/g/42/1t.jpg" /></a>
          <a href="/g/42/2/"><img data-src="https://cdn.gallery-archive.example/g/42/2t.jpg" /></a>
          <a href="/g/42/3/"><img data-src="https://cdn.gallery-archive.example/g/42/3t.jpg" /></a>
          <a href="/g/42/4/"><img data-src="https://cdn.gallery-archive.example/g/42/4t.jpg" /></a>
        </div>
      </body>
    </html>"#;

    let page_url = Url::parse("https://gallery-archive.example/g/42/").unwrap();
    let doc = Html::parse_document(gallery_html);
    let (genres, tags) = extract_tags_and_genres(&doc);
    assert_eq!(genres, Vec::<String>::new(), "expected no genres");
    assert_eq!(tags, vec!["doujinshi", "full color", "original"]);
    let (_, artists) = extract_creators(&doc);
    assert_eq!(artists, vec!["Studio Sun"]);
    assert!(detect_adult_signals(
        &page_url,
        gallery_html,
        &genres,
        &tags
    ));

    let manga = parse_gallery_manga(gallery_html, &page_url, &page_url)
        .expect("gallery work must synthesize a single Full Gallery chapter");
    assert_eq!(manga.title, "Moonlit Sketchbook");
    assert_eq!(manga.chapters.len(), 1);
    assert_eq!(manga.chapters[0].name, "Full Gallery (4 pages)");
    assert_eq!(manga.tags, vec!["doujinshi", "full color", "original"]);

    let chapter = parse_gallery_chapter(gallery_html, &page_url, &page_url)
        .expect("gallery pages must resolve");
    assert_eq!(chapter.images.len(), 4);
    assert_eq!(
        chapter.images[0].url.as_str(),
        "https://cdn.gallery-archive.example/g/42/1.jpg"
    );
    assert!(
        chapter.images[0]
            .fallbacks
            .iter()
            .any(|u| u.as_str().ends_with("/1.webp"))
    );

    let (full, fbs) = promote_thumbnail_to_fullsize(
        &Url::parse("https://cdn.gallery-archive.example/g/99/7t.png").unwrap(),
    );
    assert_eq!(
        full.as_str(),
        "https://cdn.gallery-archive.example/g/99/7.png"
    );
    assert!(fbs.iter().any(|u| u.as_str().ends_with("/7.jpg")));
}

#[test]
fn universal_pagination_and_dynamic_filter_extraction_work() {
    let html = r#"
    <html>
      <body>
        <form action="/filter" method="get">
          <input type="checkbox" name="genre[]" id="g-act" value="action" /><label for="g-act">Action</label>
          <input type="checkbox" name="genre[]" id="g-rom" value="romance" /><label for="g-rom">Romance</label>
          <label for="sel-type">Format</label>
          <select name="format" id="sel-type">
            <option value="">All</option>
            <option value="manga">Manga</option>
            <option value="manhwa">Manhwa</option>
          </select>
        </form>
        <div class="pagination">
          <span class="current">1</span>
          <a href="/catalog/page/2/">2</a>
          <a href="/catalog/page/3/">3</a>
          <a href="/catalog/page/48/">48</a>
          <a class="next" href="/catalog/page/2/">Next</a>
        </div>
      </body>
    </html>"#;

    let page_url = Url::parse("https://public-comics.example/catalog/").unwrap();
    let doc = Html::parse_document(html);

    let pag = extract_universal_pagination(&doc, &page_url, &page_url, true);
    assert_eq!(pag.current_page, 1);
    assert_eq!(pag.total_pages, Some(48));
    assert_eq!(
        pag.next_url.as_ref().map(Url::as_str),
        Some("https://public-comics.example/catalog/page/2/")
    );
    let jumped = apply_page_to_template(pag.page_url_template.as_deref().unwrap(), 19).unwrap();
    assert_eq!(
        jumped.as_str(),
        "https://public-comics.example/catalog/page/19/"
    );

    let schema: SiteFilterSchema = extract_generic_filter_schema(&doc, &page_url, None);
    assert_eq!(schema.include_tag_param.as_deref(), Some("genre[]"));
    assert_eq!(schema.tags.len(), 2);
    assert_eq!(schema.extra_axes.len(), 1);
    assert_eq!(schema.extra_axes[0].key, "format");

    let mut items = vec![
        CatalogEntry {
            url: Url::parse("https://public-comics.example/m/1").unwrap(),
            title: "Veteran Saga".to_owned(),
            alt_titles: Vec::new(),
            cover: None,
            latest_chapter: Some("Chapter 120".to_owned()),
            status: None,
            genres: vec!["Action".to_owned()],
            source_id: None,
            chapter_count: Some(120),
            updated_at: Some("3 hours ago".to_owned()),
        },
        CatalogEntry {
            url: Url::parse("https://public-comics.example/m/2").unwrap(),
            title: "Short Old".to_owned(),
            alt_titles: Vec::new(),
            cover: None,
            latest_chapter: Some("Chapter 5".to_owned()),
            status: None,
            genres: vec!["Romance".to_owned()],
            source_id: None,
            chapter_count: Some(5),
            updated_at: Some("2 months ago".to_owned()),
        },
    ];
    let q = CatalogFilterQuery {
        query: None,
        include_tags: vec!["action".to_owned()],
        exclude_tags: vec!["romance".to_owned()],
        min_chapters: Some(50),
        updated_within: UpdatedWithinFilter::Days7,
        extra: BTreeMap::new(),
    };
    filter_entries_client_side(
        &mut items,
        &schema,
        &q,
        UnhandledFilterMask {
            include_tags: true,
            exclude_tags: true,
            min_chapters: true,
            updated_within: true,
        },
    );
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Veteran Saga");
}

#[test]
fn classifies_user_inputs_and_computes_similarity_and_mirror_override() {
    match classify_user_input(
        "rtmaga://manga?id=42&source=custom_1&url=https://old.example/a&title=Demo",
    ) {
        UserQueryKind::AppDeepLink {
            manga_id,
            source_key,
            url,
            title,
        } => {
            assert_eq!(manga_id, Some(42));
            assert_eq!(source_key.as_deref(), Some("custom_1"));
            assert_eq!(url.as_deref(), Some("https://old.example/a"));
            assert_eq!(title.as_deref(), Some("Demo"));
        }
        other => panic!("expected AppDeepLink, got {other:?}"),
    }

    assert!(matches!(
        classify_user_input("alpha-comics.example/manga/demo"),
        UserQueryKind::WebUrl(_)
    ));
    assert_eq!(
        classify_user_input("solo sword master"),
        UserQueryKind::KeywordSearch("solo sword master".to_owned())
    );

    assert!(within_edit_ratio(
        "Star Forge Chronicle",
        "Star Forge Chronicls",
        0.20
    ));
    assert!(!within_edit_ratio(
        "Star Forge",
        "Totally Different Title",
        0.20
    ));

    let root = normalize_source_root("https://www.alpha-comics.example/manga/123?ref=top").unwrap();
    assert_eq!(root.as_str(), "https://www.alpha-comics.example/");

    let orig = Url::parse("https://old-mirror.example/manga/star-forge?lang=en").unwrap();
    let mirror = Url::parse("https://new-mirror.example").unwrap();
    let rewritten = rewrite_domain_override(&orig, &mirror);
    assert_eq!(
        rewritten.as_str(),
        "https://new-mirror.example/manga/star-forge?lang=en"
    );
}

#[test]
fn landing_page_catalog_discovery_ranks_primary_cta_and_rejects_non_comic_sites() {
    use mangacore::{discover_landing_catalog_candidates, is_root_landing_url};

    let root_url = Url::parse("https://landing-demo.example/").unwrap();
    assert!(is_root_landing_url(&root_url));
    assert!(is_root_landing_url(
        &Url::parse("https://landing-demo.example/?page=2").unwrap()
    ));
    assert!(!is_root_landing_url(
        &Url::parse("https://landing-demo.example/truyen-tranh-moi").unwrap()
    ));

    let splash_html = r#"<html><body>
      <section class="backhome">
        <h1>COMIC PORTAL CHÍNH THỨC</h1>
        <a href="https://landing-demo.example/truyen-tranh-moi" class="button-primary"><span>ĐỌC NGAY</span></a>
        <a href="https://landing-demo.example/tim-truyen/manhwa" class="button-secondary">Manhwa</a>
        <a href="https://social-external.example.com/comicportal" class="button-primary">Social</a>
      </section>
      <footer><a href="https://landing-demo.example/review">Review</a></footer>
    </body></html>"#;
    let doc = Html::parse_document(splash_html);
    let candidates = discover_landing_catalog_candidates(&doc, &root_url);
    assert_eq!(
        candidates.first().map(Url::as_str),
        Some("https://landing-demo.example/truyen-tranh-moi")
    );
    assert!(
        !candidates
            .iter()
            .any(|u| u.as_str().contains("social-external"))
    );
    assert!(!candidates.iter().any(|u| u.path().contains("review")));

    let company_html = r#"<html><body>
      <h1>Acme Cloud</h1>
      <a href="https://acme.example/about" class="button-primary">About Us</a>
      <a href="https://acme.example/pricing" class="button-secondary">Pricing</a>
    </body></html>"#;
    let company_url = Url::parse("https://acme.example/").unwrap();
    let company_doc = Html::parse_document(company_html);
    assert_eq!(
        discover_landing_catalog_candidates(&company_doc, &company_url),
        Vec::<url::Url>::new()
    );
}

#[test]
fn wpcomics_filter_schema_avoids_forced_404_endpoint_when_absent() {
    use mangacore::build_filtered_catalog_url;

    let base = Url::parse("https://wpcomics-demo.example/").unwrap();
    let html_no_adv = r#"<html><body>
      <div class="ModuleContent"><div class="items">
        <div class="item"><a href="/truyen-tranh/alpha"><img src="/a.jpg"/></a></div>
        <div class="item"><a href="/truyen-tranh/beta"><img src="/b.jpg"/></a></div>
        <div class="item"><a href="/truyen-tranh/gamma"><img src="/c.jpg"/></a></div>
      </div></div>
      <nav>
        <a href="/tim-truyen/action-95">Action</a>
        <a href="/tim-truyen/comedy-99">Comedy</a>
      </nav>
    </body></html>"#;
    let doc_no_adv = Html::parse_document(html_no_adv);
    let schema = extract_generic_filter_schema(&doc_no_adv, &base, Some(CmsKind::WpComics));
    assert!(schema.filter_endpoint.is_none());
    assert!(schema.include_tag_param.is_none());
    assert!(schema.tags.iter().any(|t| t.id == "action-95"));

    let single_tag = CatalogFilterQuery {
        include_tags: vec!["action-95".to_owned()],
        ..CatalogFilterQuery::default()
    };
    let (routed, mask) = build_filtered_catalog_url(
        &base,
        None,
        CmsKind::WpComics,
        None,
        None,
        &schema,
        &single_tag,
        1,
    )
    .unwrap();
    assert_eq!(
        routed.as_str(),
        "https://wpcomics-demo.example/tim-truyen/action-95"
    );
    assert!(!mask.include_tags);

    let html_with_adv = r#"<html><body>
      <a href="/tim-truyen-nang-cao">Tìm nâng cao</a>
    </body></html>"#;
    let doc_with_adv = Html::parse_document(html_with_adv);
    let adv_schema = extract_generic_filter_schema(&doc_with_adv, &base, Some(CmsKind::WpComics));
    assert_eq!(
        adv_schema.filter_endpoint.as_deref(),
        Some("https://wpcomics-demo.example/tim-truyen-nang-cao")
    );
    assert_eq!(adv_schema.include_tag_param.as_deref(), Some("genres"));
}

#[test]
fn multilingual_landing_catalog_pagination_nav_and_time_parsing_work() {
    use mangacore::parse::nav::extract_prev_next;
    use mangacore::source::generic::{GenericSource, discover_search_template};
    use mangacore::{UrlKind, discover_landing_catalog_candidates, estimate_age_hours_from_label};

    for (root_str, html, expected) in [
        (
            "https://zh-demo.example/",
            r#"<html><body><a href="/shuku" class="button-primary">立即阅读</a></body></html>"#,
            "https://zh-demo.example/shuku",
        ),
        (
            "https://ja-demo.example/",
            r#"<html><body><a href="/works" class="btn-primary">作品一覧</a></body></html>"#,
            "https://ja-demo.example/works",
        ),
        (
            "https://ko-demo.example/",
            r#"<html><body><a href="/webtoon" class="cta">바로보기</a></body></html>"#,
            "https://ko-demo.example/webtoon",
        ),
        (
            "https://en-demo.example/en/",
            r#"<html><body><a href="/en/manga" class="button-primary">Read Now</a></body></html>"#,
            "https://en-demo.example/en/manga",
        ),
    ] {
        let u = Url::parse(root_str).unwrap();
        let d = Html::parse_document(html);
        let cands = discover_landing_catalog_candidates(&d, &u);
        assert_eq!(cands.first().map(Url::as_str), Some(expected));
    }

    let cjk_catalog_html = r#"<html><body>
      <form action="/search" method="get"><input type="text" name="wd" /></form>
      <div class="manga-card"><a href="/comic/1"><img src="/1.jpg" alt="" /></a><h3>星辰变</h3></div>
      <div class="manga-card"><a href="/comic/2"><img src="/2.jpg" alt="" /></a><h3>斗破苍穹</h3></div>
      <div class="manga-card"><a href="/comic/3"><img src="/3.jpg" alt="" /></a><h3>武动乾坤</h3></div>
      <div class="manga-card"><a href="/comic/4"><img src="/4.jpg" alt="" /></a><h3>完美世界</h3></div>
      <div class="pagination"><a href="/list?p=2">下一页</a></div>
    </body></html>"#;
    let cat_url = Url::parse("https://zh-demo.example/list").unwrap();
    let cat = GenericSource::parse_catalog_html(cjk_catalog_html, &cat_url, UrlKind::CatalogPage)
        .expect("CJK catalog cards with sibling h3 titles must parse");
    assert_eq!(cat.entries.len(), 4);
    assert_eq!(cat.entries[0].title, "星辰变");
    assert_eq!(
        cat.pagination.next_url.as_ref().map(Url::as_str),
        Some("https://zh-demo.example/list?p=2")
    );
    let doc_cjk = Html::parse_document(cjk_catalog_html);
    assert_eq!(
        discover_search_template(&doc_cjk, &cat_url).as_deref(),
        Some("https://zh-demo.example/search?wd={query}")
    );

    let ch_url = Url::parse("https://ja-demo.example/comic/1/ch-5").unwrap();
    let ch_html = r#"<html><body>
      <a href="/comic/1/ch-4">前の話</a>
      <a href="/comic/1/ch-6">次の話</a>
    </body></html>"#;
    let ch_doc = Html::parse_document(ch_html);
    let nav = extract_prev_next(&ch_doc, &ch_url, &ch_url);
    assert_eq!(
        nav.prev.as_ref().map(Url::as_str),
        Some("https://ja-demo.example/comic/1/ch-4")
    );
    assert_eq!(
        nav.next.as_ref().map(Url::as_str),
        Some("https://ja-demo.example/comic/1/ch-6")
    );

    assert_eq!(estimate_age_hours_from_label("3小时前"), Some(3));
    assert_eq!(estimate_age_hours_from_label("5時間前"), Some(5));
    assert_eq!(estimate_age_hours_from_label("2일 전"), Some(48));
    assert_eq!(estimate_age_hours_from_label("3 giờ trước"), Some(3));
    assert_eq!(estimate_age_hours_from_label("4 hours ago"), Some(4));
    assert!(estimate_age_hours_from_label("2026年12月08日").is_some());
}
