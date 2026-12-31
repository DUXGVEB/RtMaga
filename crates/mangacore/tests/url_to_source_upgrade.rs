use std::collections::BTreeMap;
use std::time::Duration;

use mangacore::catalog::parser::{parse_catalog_from_json_payloads, parse_catalog_html};
use mangacore::cms::CmsKind;
use mangacore::http::HttpClient;
use mangacore::network_foundation::ClearanceStore;
use mangacore::parse::filters::{
    CatalogFilterQuery, build_filtered_catalog_url, extract_filter_schema_from_html,
};
use mangacore::recognize::UrlKind;
use url::Url;

fn must_url(raw: &str) -> Url {
    Url::parse(raw).expect("valid synthetic test url")
}

#[test]
fn clearance_store_and_http_client_persist_all_cookies_and_webview_ua() {
    let store = ClearanceStore::new();
    let webview_ua = "Mozilla/5.0 (Linux; Android 15; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/136.0.0.0 Mobile Safari/537.36";
    store.set(
        "www.site.example",
        webview_ua,
        "cf_clearance=tok_abc; session_id=sid_999",
        Duration::from_hours(24),
    );

    let entry = store
        .get_active_for_domain("api.site.example")
        .expect("registrable domain match must return clearance regardless of default UA");
    assert_eq!(entry.user_agent, webview_ua);
    assert!(entry.cookie_header.contains("cf_clearance=tok_abc"));
    assert!(entry.cookie_header.contains("session_id=sid_999"));

    let http = HttpClient::new().expect("http client builds");
    http.set_clearance(
        "www.site.example",
        webview_ua,
        "cf_clearance=tok_abc; session_id=sid_999",
        Duration::from_hours(24),
    );
    let root_url = must_url("https://site.example/manga");
    let sub_url = must_url("https://api.site.example/v2/comics");
    let root_cookies = http
        .cookie_header_for(&root_url)
        .expect("jar must contain imported clearance cookies on root host");
    assert!(root_cookies.contains("cf_clearance=tok_abc"));
    assert!(root_cookies.contains("session_id=sid_999"));
    let sub_cookies = http
        .cookie_header_for(&sub_url)
        .expect("jar must share domain-scoped clearance cookies with subdomains");
    assert!(sub_cookies.contains("cf_clearance=tok_abc"));
    assert_eq!(
        http.clearance_user_agent_for(&root_url).as_deref(),
        Some(webview_ua)
    );
}

#[test]
fn parse_catalog_html_extracts_tailwind_utility_spa_cards_and_next_data_json() {
    let tailwind_html = r#"
        <!doctype html>
        <html>
          <head><title>Demo SPA</title></head>
          <body>
            <main>
              <div class="grid grid-cols-2 gap-4">
                <div class="flex flex-col gap-2">
                  <a href="/mangas/101" class="block aspect-[2/3] overflow-hidden rounded">
                    <img src="https://cdn.example/101.webp" alt="" />
                  </a>
                  <div class="truncate">
                    <a href="/mangas/101" class="font-bold">Sky Blade</a>
                  </div>
                </div>
                <div class="flex flex-col gap-2">
                  <a href="/mangas/102" class="block aspect-[2/3] overflow-hidden rounded">
                    <img src="https://cdn.example/102.webp" alt="" />
                  </a>
                  <div class="truncate">
                    <a href="/mangas/102" class="font-bold">Iron Dawn</a>
                  </div>
                </div>
                <div class="flex flex-col gap-2">
                  <a href="/mangas/103" class="block aspect-[2/3] overflow-hidden rounded">
                    <img src="https://cdn.example/103.webp" alt="" />
                  </a>
                  <div class="truncate">
                    <a href="/mangas/103" class="font-bold">Star Forge</a>
                  </div>
                </div>
                <div class="flex flex-col gap-2">
                  <a href="/mangas/104" class="block aspect-[2/3] overflow-hidden rounded">
                    <img src="https://cdn.example/104.webp" alt="" />
                  </a>
                  <div class="truncate">
                    <a href="/mangas/104" class="font-bold">Moon Rift</a>
                  </div>
                </div>
              </div>
            </main>
          </body>
        </html>
    "#;
    let parsed = parse_catalog_html(
        tailwind_html,
        &must_url("https://spa.example/"),
        UrlKind::CatalogPage,
    )
    .expect("tailwind utility cards with split image/title anchors must parse");
    assert_eq!(parsed.entries.len(), 4);
    assert_eq!(parsed.entries[0].title, "Sky Blade");
    assert_eq!(
        parsed.entries[0].cover.as_ref().map(Url::as_str),
        Some("https://cdn.example/101.webp")
    );

    let xhr_json = r#"{
        "data": [
            { "id": 501, "name": "Cloud Walker", "cover_url": "https://cdn.example/501.jpg", "newest_chapter_number": "42" },
            { "id": 502, "name": "Dust Runner", "cover_url": "https://cdn.example/502.jpg", "newest_chapter_number": "18" },
            { "id": 503, "name": "Flame Heart", "cover_url": "https://cdn.example/503.jpg", "newest_chapter_number": "7" },
            { "id": 504, "name": "Ocean Echo", "cover_url": "https://cdn.example/504.jpg", "newest_chapter_number": "99" }
        ]
    }"#;
    let json_cat = parse_catalog_from_json_payloads(
        &[(
            must_url("https://spa.example/api/v2/mangas/recently_updated?page=1"),
            xhr_json.to_owned(),
        )],
        &must_url("https://spa.example/"),
        "<title>Demo SPA</title>",
        UrlKind::CatalogPage,
    )
    .expect("generic XHR JSON comic list must parse");
    assert_eq!(json_cat.entries.len(), 4);
    assert_eq!(json_cat.entries[0].title, "Cloud Walker");
    assert_eq!(
        json_cat.entries[0].url.as_str(),
        "https://spa.example/mangas/501"
    );
    assert_eq!(
        json_cat.entries[0].cover.as_ref().map(Url::as_str),
        Some("https://cdn.example/501.jpg")
    );
}

#[test]
fn query_param_tag_links_and_non_form_checkboxes_build_filtered_urls() {
    let html = r#"
        <!doctype html>
        <html>
          <body>
            <nav>
              <a href="/browser?genres[]=6">Action</a>
              <a href="/browser?genres[]=12">Fantasy</a>
              <a href="/browser?genres[]=18">Comedy</a>
            </nav>
            <div class="filters-panel">
              <input type="checkbox" name="genres[]" value="24" id="g24" />
              <label for="g24">Adventure</label>
            </div>
          </body>
        </html>
    "#;
    let base = must_url("https://catalog.example/");
    let schema = extract_filter_schema_from_html(html, &base, None);
    assert_eq!(
        schema.filter_endpoint.as_deref(),
        Some("https://catalog.example/browser")
    );
    assert_eq!(schema.include_tag_param.as_deref(), Some("genres[]"));
    assert!(
        schema
            .tags
            .iter()
            .any(|t| t.id == "6" && t.label == "Action")
    );
    assert!(
        schema
            .tags
            .iter()
            .any(|t| t.id == "24" && t.label == "Adventure")
    );

    let query = CatalogFilterQuery {
        include_tags: vec!["6".to_owned(), "12".to_owned()],
        ..CatalogFilterQuery::default()
    };
    let (filtered_url, unhandled) = build_filtered_catalog_url(
        &base,
        None,
        CmsKind::UniversalHeuristic,
        None,
        None,
        &schema,
        &query,
        1,
    )
    .expect("filtered url must build");
    assert!(
        !unhandled.include_tags,
        "server query param handles include_tags"
    );
    assert_eq!(filtered_url.path(), "/browser");
    let genre_vals: Vec<String> = filtered_url
        .query_pairs()
        .filter(|(k, _)| k == "genres[]")
        .map(|(_, v)| v.into_owned())
        .collect();
    assert_eq!(genre_vals, vec!["6".to_owned(), "12".to_owned()]);

    let path_tag_html = r#"
        <html><body>
          <a href="/genres/action">Action</a>
        </body></html>
    "#;
    let path_schema = extract_filter_schema_from_html(path_tag_html, &base, None);
    let mut extra = BTreeMap::new();
    extra.insert("sort".to_owned(), vec!["popular".to_owned()]);
    let path_query = CatalogFilterQuery {
        include_tags: vec!["action".to_owned()],
        extra,
        ..CatalogFilterQuery::default()
    };
    let (tag_url, path_unhandled) = build_filtered_catalog_url(
        &base,
        None,
        CmsKind::UniversalHeuristic,
        None,
        None,
        &path_schema,
        &path_query,
        1,
    )
    .expect("path tag with extra axis must build");
    assert!(!path_unhandled.include_tags);
    assert_eq!(tag_url.path(), "/genres/action");
    assert_eq!(tag_url.query(), Some("sort=popular"));
}

#[test]
fn embedded_json_filter_schema_and_hydrated_genres_in_route_correctly() {
    let spa_json_html = r#"
        <!doctype html>
        <html><body>
          <div id="app-root"></div>
          <script type="application/json" id="initial-data">
            {
              "page": "browse",
              "list": {
                "options": {
                  "genres": [
                    { "id": 6, "label": "Action", "slug": "action" },
                    { "id": 12, "label": "Fantasy", "slug": "fantasy" },
                    { "id": 23, "label": "Romance", "slug": "romance" }
                  ],
                  "statuses": [
                    { "id": "releasing", "label": "Releasing" },
                    { "id": "finished", "label": "Finished" }
                  ],
                  "sorts": [
                    ["chapter_updated_at:desc", "Latest update"],
                    ["score:desc", "Highest rated"]
                  ]
                }
              }
            }
          </script>
        </body></html>
    "#;
    let spa_schema = extract_filter_schema_from_html(
        spa_json_html,
        &must_url("https://spa-cat.example/browse"),
        None,
    );
    assert_eq!(spa_schema.tags.len(), 3);
    assert!(!spa_schema.has_routable_tags());
    let statuses_axis = spa_schema
        .extra_axes
        .iter()
        .find(|a| a.key == "statuses")
        .expect("statuses axis must exist");
    assert_eq!(statuses_axis.options[0].value, "");
    assert_eq!(statuses_axis.options[0].label, "Any");
    assert!(spa_schema.extra_axes.iter().any(|a| a.key == "sorts"));

    let hydrated_genres_html = r#"
        <html><body>
          <main>
            <a href="/browse?genres_in=6"><span>Action</span><span>20,111</span></a>
            <a href="/browse?genres_in=12"><span>Fantasy</span><span>(28,962)</span></a>
          </main>
        </body></html>
    "#;
    let hydrated_schema = extract_filter_schema_from_html(
        hydrated_genres_html,
        &must_url("https://spa-cat.example/genres"),
        None,
    );
    assert!(hydrated_schema.has_routable_tags());
    assert_eq!(hydrated_schema.tags[0].label, "Action");
    assert_eq!(hydrated_schema.tags[1].label, "Fantasy");
    assert_eq!(
        hydrated_schema.include_tag_param.as_deref(),
        Some("genres_in")
    );
    assert_eq!(
        hydrated_schema.filter_endpoint.as_deref(),
        Some("https://spa-cat.example/browse")
    );
    let merged =
        mangacore::parse::filters::merge_filter_schemas(Some(&spa_schema), hydrated_schema);
    let (spa_filtered, spa_unhandled) = build_filtered_catalog_url(
        &must_url("https://spa-cat.example/"),
        None,
        CmsKind::UniversalHeuristic,
        None,
        None,
        &merged,
        &CatalogFilterQuery {
            include_tags: vec!["6".to_owned()],
            ..CatalogFilterQuery::default()
        },
        1,
    )
    .expect("hydrated SPA filter url must build");
    assert!(!spa_unhandled.include_tags);
    assert_eq!(
        spa_filtered.as_str(),
        "https://spa-cat.example/browse?genres_in=6"
    );
}

#[test]
fn large_manga_grid_avoids_quadratic_parent_scan_and_filters_community_links() {
    use std::fmt::Write;
    let mut cards = String::from(
        r#"<div class="community-feed"><a href="/community/post-1"><img src="https://cdn.example/c1.jpg" alt="Forum Chat">Forum Chat</a><a href="/forum/topic-2"><img src="https://cdn.example/c2.jpg" alt="General Talk">General Talk</a></div><div class="manga-grid">"#,
    );
    for i in 1..=100 {
        let _ = write!(
            cards,
            r#"<div class="manga-card"><a href="/manga/series-{i}"><img src="https://cdn.example/m{i}.jpg" alt="Series {i}"></a><a class="title" href="/manga/series-{i}">Series {i}</a><a class="genre" href="/genre/g{i}">Tag{i}</a></div>"#
        );
    }
    cards.push_str("</div>");
    let html = format!("<!doctype html><html><body><main>{cards}</main></body></html>");
    let started = std::time::Instant::now();
    let cat = parse_catalog_html(
        &html,
        &must_url("https://grid.example/"),
        UrlKind::CatalogPage,
    )
    .expect("large manga grid must parse");
    assert_eq!(
        cat.entries.len(),
        100,
        "forum/community links must be skipped"
    );
    assert_eq!(
        cat.entries[0].genres,
        vec!["Tag1".to_owned()],
        "card ancestor must not climb to whole .manga-grid container"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_millis(500),
        "100-card grid parse must stay linear and fast, took {:?}",
        started.elapsed()
    );
}

#[test]
fn nested_image_wrapper_inside_item_climbs_to_card_without_regressing_grid() {
    use std::fmt::Write;
    let mut items = String::from(r#"<div id="book_list" class="d-grid">"#);
    for i in 1..=20 {
        let _ = write!(
            items,
            r#"<div class="item"><div class="wrap_img"><a href="/manga/story-{i}"><img src="https://cdn.example/s{i}.jpg" alt="Cover"></a></div><div class="text"><h3 class="title"><a href="/manga/story-{i}">Story Title {i}</a></h3><div class="chapters"><a href="/manga/story-{i}/c10">Chapter 10</a></div></div></div>"#
        );
    }
    items.push_str("</div>");
    let html = format!("<!doctype html><html><body><main>{items}</main></body></html>");
    let cat = parse_catalog_html(
        &html,
        &must_url("https://wrapped.example/"),
        UrlKind::WebsiteHome,
    )
    .expect("wrapped item grid must parse");
    assert_eq!(cat.entries.len(), 20);
    assert_eq!(cat.entries[0].title, "Story Title 1");
    assert_eq!(cat.entries[19].title, "Story Title 20");
}

#[test]
fn rejects_banner_and_image_path_titles_and_extracts_card_meta_single_pass() {
    let html = r#"<!doctype html><html><body><main>
      <div class="promo-slider">
        <a href="/truyen/promo-1"><img src="https://cdn.example/image/banner/p1.jpg" alt="/image/banner/1Mz0O54?code=yes"></a>
        <a href="/image/banner/direct"><img src="https://cdn.example/b2.jpg" alt="Banner Promo"></a>
      </div>
      <ul class="book-list">
        <li>
          <div class="book_avatar"><a href="/truyen/alpha-1"><img src="https://cdn.example/c1.jpg" alt="Alpha One"></a></div>
          <div class="book_info">
            <h3><a href="/truyen/alpha-1">Alpha One</a></h3>
            <span class="latest-chapter">Chapter 42</span>
            <time>2 hours ago</time>
            <div class="genres"><a href="/the-loai/action">Action</a><a href="/the-loai/comedy">Comedy</a></div>
          </div>
        </li>
        <li>
          <div class="book_avatar"><a href="/truyen/beta-2"><img src="https://cdn.example/c2.jpg" alt="Beta Two"></a></div>
          <div class="book_info"><h3><a href="/truyen/beta-2">Beta Two</a></h3></div>
        </li>
        <li>
          <div class="book_avatar"><a href="/truyen/gamma-3"><img src="https://cdn.example/c3.jpg" alt="Gamma Three"></a></div>
          <div class="book_info"><h3><a href="/truyen/gamma-3">Gamma Three</a></h3></div>
        </li>
        <li>
          <div class="book_avatar"><a href="/truyen/delta-4"><img src="https://cdn.example/c4.jpg" alt="Delta Four"></a></div>
          <div class="book_info"><h3><a href="/truyen/delta-4">Delta Four</a></h3></div>
        </li>
      </ul>
    </main></body></html>"#;
    let cat = parse_catalog_html(
        html,
        &must_url("https://banners.example/"),
        UrlKind::WebsiteHome,
    )
    .expect("catalog must parse cleanly without banner noise");
    assert_eq!(cat.entries.len(), 4);
    assert_eq!(cat.entries[0].title, "Alpha One");
    assert_eq!(cat.entries[0].latest_chapter.as_deref(), Some("Chapter 42"));
    assert_eq!(cat.entries[0].chapter_count, Some(42));
    assert_eq!(cat.entries[0].updated_at.as_deref(), Some("2 hours ago"));
    assert_eq!(
        cat.entries[0].genres,
        vec!["Action".to_owned(), "Comedy".to_owned()]
    );
    assert!(!cat.entries.iter().any(|e| e.title.starts_with("/image/")));
}
