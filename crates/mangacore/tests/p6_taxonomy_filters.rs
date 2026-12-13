//! P6 Tag, Taxonomy, Filter Form Validation & `signatures.v1.json` (Part 11.4–11.5, A12)
//! 8-fixture mock suite + golden signature parity checks.

mod support;

use std::collections::BTreeMap;
use std::time::Instant;

use mangacore::{
    CatalogEntry, CmsKind, FormControlKind, SignatureLoadError, discover_get_filter_forms,
    discover_opensearch_link, discover_taxonomy_links_and_template, embedded_signatures,
    extract_series_tags_v2, load_signatures_from_str, normalize_tag_for_matching,
    parse_opensearch_xml, validate_effective_filter_controls,
};
use scraper::{Html, Selector};
use url::Url;

use support::{
    Metric127Fixture, MockResponse, MockServer, local_test_http_client, write_metric_127_suite,
};

fn parse_mock_cards(doc: &Html, base: &Url) -> Vec<CatalogEntry> {
    let sel = Selector::parse(".card a[href]").expect("valid card selector");
    doc.select(&sel)
        .filter_map(|a| {
            let href = a.value().attr("href")?;
            let url = base.join(href).ok()?;
            let title = a.text().collect::<String>().trim().to_owned();
            Some(CatalogEntry {
                url,
                title,
                alt_titles: Vec::new(),
                cover: None,
                latest_chapter: None,
                status: None,
                genres: Vec::new(),
                source_id: None,
                chapter_count: None,
                updated_at: None,
            })
        })
        .collect()
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "runs all 8 P6 taxonomy/filter/OpenSearch mock fixtures and signatures golden assertions"
)]
async fn p6_taxonomy_filters_and_signatures_eight_fixtures() {
    let started = Instant::now();

    let server = MockServer::start(|req| match (req.path.as_str(), req.query.as_deref()) {
        // Fixture 4: Filter page where `status=completed` changes cards, but `fake_region` and `unused_year` are ignored!
        ("/catalog", None | Some("fake_region=jp" | "unused_year=2024")) => MockResponse::html(
            r#"<html><body>
              <div class="card"><a href="/series/alpha">Alpha</a></div>
              <div class="card"><a href="/series/beta">Beta</a></div>
              <div class="card"><a href="/series/gamma">Gamma</a></div>
            </body></html>"#,
        ),
        ("/catalog", Some("status=completed")) => MockResponse::html(
            r#"<html><body>
              <div class="card"><a href="/series/beta">Beta</a></div>
            </body></html>"#,
        ),
        // Fixture 6: OpenSearch XML endpoint
        ("/opensearch.xml", _) => MockResponse::xml(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/">
              <ShortName>MockCatalog</ShortName>
              <Url type="text/html" template="/search?q={searchTerms}&amp;page=1"/>
            </OpenSearchDescription>"#,
        ),
        _ => MockResponse::status_only(404),
    })
    .await;

    let http = local_test_http_client();
    let base = server.base_url().clone();
    let mut metrics = Vec::new();
    let mut push_ok = |id: &str, layer: &str| {
        metrics.push(Metric127Fixture {
            fixture_id: id.to_owned(),
            card_completeness_ratio: 1.0,
            series_found: 1,
            series_expected: 1,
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

    // 1. Multilingual taxonomy discovery + UP5 template synthesis + NFKC/diacritic matching
    let tax_html = r#"<html><body>
      <nav>
        <a href="/the-loai/hanh-dong">Hành Động (1,240)</a>
        <a href="/the-loai/lang-man">Lãng Mạn</a>
        <a href="/the-loai/phieu-luu">Phiêu Lưu</a>
        <a href="/genre/action">Ａｃｔｉｏｎ</a>
      </nav>
    </body></html>"#;
    let tax = discover_taxonomy_links_and_template(&Html::parse_document(tax_html), &base);
    assert!(tax.terms.len() >= 4, "multilingual terms discovered");
    let vi_action = tax
        .terms
        .iter()
        .find(|t| t.slug == "hanh-dong")
        .expect("Vietnamese term found");
    assert_eq!(
        vi_action.display_label, "Hành Động",
        "display label keeps diacritics"
    );
    assert_eq!(
        vi_action.normalized_key, "hanh dong",
        "matching key strips diacritics"
    );
    assert_eq!(
        normalize_tag_for_matching("Ａｃｔｉｏｎ"),
        "action",
        "fullwidth NFKC folds to ASCII"
    );
    let vi_tpl = tax
        .templates
        .iter()
        .find(|t| t.template.contains("/the-loai/{slug}"))
        .expect("UP5 template learned for /the-loai/{slug}");
    let synthesized = vi_tpl.synthesize("kinh-di").expect("synthesized URL");
    assert!(synthesized.path().ends_with("/the-loai/kinh-di"));
    push_ok("p6_01_multilingual_taxonomy_up5", "taxonomy_up5");

    // 2. Tags extracted from JSON-LD `genre` and `keywords`
    let ld_html = r#"<html><head>
      <script type="application/ld+json">
        {"@context":"https://schema.org","@type":"Book","name":"Starlight","genre":["Sci-Fi","Slice of Life"],"keywords":"Space, Mecha, Sci-Fi"}
      </script>
    </head><body><h1>Starlight</h1></body></html>"#;
    let ld_tags = extract_series_tags_v2(&Html::parse_document(ld_html), &base, &[]);
    assert!(ld_tags.normalized_keys.contains(&"sci fi".to_owned()));
    assert!(
        ld_tags
            .normalized_keys
            .contains(&"slice of life".to_owned())
    );
    assert!(ld_tags.normalized_keys.contains(&"space".to_owned()));
    assert!(ld_tags.normalized_keys.contains(&"mecha".to_owned()));
    assert_eq!(ld_tags.tags.len(), 4, "duplicate Sci-Fi deduplicated");
    push_ok("p6_02_json_ld_tags", "json_ld");

    // 3. Tags extracted from custom learned taxonomy template links on a series page
    let custom_tpl = mangacore::TaxonomyTemplate {
        template: format!("{}/topic/{{slug}}", base.as_str().trim_end_matches('/')),
        prefix: format!("{}/topic/", base.as_str().trim_end_matches('/')),
        suffix: String::new(),
        sample_count: 5,
    };
    let series_html = r#"<html><body>
      <div class="meta">
        <a href="/topic/mystery">Mystery</a>
        <a href="/topic/historical">Historical</a>
        <a href="/unrelated/foo">Ignore Me</a>
      </div>
    </body></html>"#;
    let link_tags =
        extract_series_tags_v2(&Html::parse_document(series_html), &base, &[custom_tpl]);
    assert_eq!(link_tags.tags, vec!["Mystery", "Historical"]);
    push_ok("p6_03_learned_template_links", "taxonomy_template");

    // 4. Filter form with 2 ignored parameters (must be hidden 2/2!) and 1 effective parameter (kept!)
    let filter_html = r#"<html><body>
      <form method="get" action="/catalog">
        <select name="status">
          <option value="">All</option>
          <option value="completed">Completed</option>
        </select>
        <select name="fake_region">
          <option value="">Any</option>
          <option value="jp">JP</option>
        </select>
        <select name="unused_year">
          <option value="">Any</option>
          <option value="2024">2024</option>
        </select>
      </form>
      <div class="card"><a href="/series/alpha">Alpha</a></div>
      <div class="card"><a href="/series/beta">Beta</a></div>
      <div class="card"><a href="/series/gamma">Gamma</a></div>
    </body></html>"#;
    let catalog_url = server.url("/catalog");
    let filter_doc = Html::parse_document(filter_html);
    let forms = discover_get_filter_forms(&filter_doc, &catalog_url);
    assert_eq!(forms.len(), 1);
    let base_cards = parse_mock_cards(&filter_doc, &catalog_url);
    let effective =
        validate_effective_filter_controls(&http, &forms[0], &base_cards, parse_mock_cards).await;
    let kept_names: Vec<&str> = effective.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        kept_names,
        vec!["status"],
        "2/2 ignored params must be hidden, only `status` kept"
    );
    push_ok("p6_04_ignored_filters_hidden", "form_validation");

    // 5. Form with NO action attribute and NO method defaults to GET on current page URL
    let no_action_html = r#"<html><body>
      <form>
        <input type="search" name="keyword" placeholder="Find title" />
        <input type="radio" name="sort" value="popular" id="s1" /><label for="s1">Popular</label>
        <input type="radio" name="sort" value="latest" id="s2" /><label for="s2">Latest</label>
      </form>
    </body></html>"#;
    let browse_url = server.url("/browse");
    let no_action_forms =
        discover_get_filter_forms(&Html::parse_document(no_action_html), &browse_url);
    assert_eq!(no_action_forms.len(), 1);
    assert_eq!(no_action_forms[0].action_url, browse_url);
    assert_eq!(no_action_forms[0].search_param.as_deref(), Some("keyword"));
    assert!(
        no_action_forms[0]
            .controls
            .iter()
            .any(|c| c.name == "sort" && c.kind == FormControlKind::Radio)
    );
    push_ok("p6_05_form_without_action", "form_default_action");

    // 6. Search template discovered via OpenSearch XML
    let os_html = r#"<html><head>
      <link rel="search" type="application/opensearchdescription+xml" href="/opensearch.xml" title="Mock" />
    </head><body></body></html>"#;
    let os_link = discover_opensearch_link(&Html::parse_document(os_html), &base)
        .expect("OpenSearch link discovered");
    let os_page = http
        .fetch_html(&os_link)
        .await
        .expect("OpenSearch XML fetched");
    let os_tpl = parse_opensearch_xml(&os_page.html, &base).expect("OpenSearch template parsed");
    assert!(
        os_tpl.contains("/search?q={query}&page=1"),
        "got template `{os_tpl}`"
    );
    push_ok("p6_06_opensearch_template", "opensearch");

    // 7. Multi-value checkbox filter builds repeated query keys
    let multi_html = r#"<html><body>
      <form action="/filter">
        <input type="checkbox" name="genre[]" value="action" id="g1" /><label for="g1">Action</label>
        <input type="checkbox" name="genre[]" value="fantasy" id="g2" /><label for="g2">Fantasy</label>
      </form>
    </body></html>"#;
    let multi_forms = discover_get_filter_forms(&Html::parse_document(multi_html), &base);
    assert_eq!(multi_forms.len(), 1);
    let mut sel = BTreeMap::new();
    sel.insert(
        "genre[]".to_owned(),
        vec!["action".to_owned(), "fantasy".to_owned()],
    );
    let built = multi_forms[0].build_url(&sel);
    let pairs: Vec<(String, String)> = built
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("genre[]".to_owned(), "action".to_owned()),
            ("genre[]".to_owned(), "fantasy".to_owned()),
        ]
    );
    push_ok("p6_07_multivalue_checkbox", "form_multivalue");

    // 8. Nested taxonomy paths (`/category/comics/action/`)
    let nested_html = r#"<html><body>
      <aside>
        <a href="/category/comics/action/">Action</a>
        <a href="/category/comics/comedy/">Comedy</a>
        <a href="/category/comics/drama/">Drama</a>
      </aside>
    </body></html>"#;
    let nested = discover_taxonomy_links_and_template(&Html::parse_document(nested_html), &base);
    let nested_tpl = nested
        .templates
        .iter()
        .find(|t| t.template.contains("/category/comics/{slug}/"))
        .expect("nested taxonomy template learned");
    let synth_nested = nested_tpl
        .synthesize("mystery")
        .expect("nested url synthesized");
    assert!(synth_nested.path().ends_with("/category/comics/mystery/"));
    push_ok("p6_08_nested_taxonomy", "taxonomy_nested");

    // Golden check for signatures.v1.json & schema rejections (A12)
    let sigs = embedded_signatures();
    assert!(sigs.card_selector_for_cms(CmsKind::Madara).is_some());
    assert!(sigs.card_selector_for_cms(CmsKind::MangaThemesia).is_some());
    assert!(sigs.card_selector_for_cms(CmsKind::WpComics).is_some());
    assert!(sigs.card_selector_for_cms(CmsKind::FlatGallery).is_some());
    assert_eq!(
        CmsKind::from_storage_str("layout.card_grid.a"),
        CmsKind::Madara
    );
    assert_eq!(
        CmsKind::from_storage_str("legacy_unknown_value"),
        CmsKind::Unknown
    );
    assert!(matches!(
        load_signatures_from_str(r#"{"schema_version":99,"signatures":[]}"#),
        Err(SignatureLoadError::UnsupportedSchemaVersion(99))
    ));

    write_metric_127_suite("p6_taxonomy_filters", &metrics);
    assert_eq!(metrics.len(), 8, "all 8 P6 fixtures must pass");
}
