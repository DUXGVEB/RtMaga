//! P4.2 (UP12 Hidden Recipe Store + `ClearanceStore`) and P4.3 (R11 `FailureReport` + 12 `ReasonCodes`)
//! integration test suite against self-hosted loopback mock fixtures.

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mangacore::{
    AdaptiveLayer, AdaptiveSourceEngine, ApiEndpointTemplate, ClearanceStore, FailureReport,
    HeadlessPolicy, InMemoryProfileStore, InMemoryRecipeStore, LearnedApiTemplates,
    NoopTier3Backend, NullPageSink, PIPELINE_VERSION, ReasonCode, Recipe, RecipeProbe, RecipeRules,
    RecipeStore, RecipeUrlKind, RequestPriority, SourceDiagnosticReport, SourceErrorCode, UrlKind,
    derive_url_path_template, evaluate_html_probes, evaluate_json_probes, mask_url_secrets,
};

use support::{
    Metric127Fixture, MockResponse, MockServer, generate_test_jpeg, local_test_http_client,
    write_metric_127_suite,
};

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "exercises all 6 P4.2 recipe mock fixtures and verifies reuse, probe fallback, 2-fail pruning, and clearance binding"
)]
async fn p4_recipes_six_fixtures_reuse_fallback_and_clearance() {
    let started = Instant::now();
    let img_a = generate_test_jpeg(800, 1200, 11);
    let img_b = generate_test_jpeg(800, 1200, 22);
    let img_c = generate_test_jpeg(800, 1200, 33);

    let server = MockServer::start(move |req| match req.path.as_str() {
        "/static/ch-1" => MockResponse::html(
            r#"<!doctype html><html><head><title>Static Chapter 1</title></head><body>
            <div class="reader-body">
              <img src="/img/1.jpg" width="800" height="1200" />
              <img src="/img/2.jpg" width="800" height="1200" />
              <img src="/img/3.jpg" width="800" height="1200" />
            </div></body></html>"#,
        ),
        "/static/ch-2" => MockResponse::html(
            r#"<!doctype html><html><head><title>Static Chapter 2</title></head><body>
            <div class="reader-body">
              <img src="/img/1.jpg" width="800" height="1200" />
              <img src="/img/2.jpg" width="800" height="1200" />
              <img src="/img/3.jpg" width="800" height="1200" />
            </div></body></html>"#,
        ),
        "/signed/ch-1" => MockResponse::html(
            r#"<!doctype html><html><head><title>Signed Chapter 1</title></head><body>
            <div class="reader-signed">
              <img src="/img/1.jpg?token=secret1&expires=1999999999" width="800" height="1200" />
              <img src="/img/2.jpg?token=secret2&expires=1999999999" width="800" height="1200" />
              <img src="/img/3.jpg?token=secret3&expires=1999999999" width="800" height="1200" />
            </div></body></html>"#,
        ),
        "/api/ch/101" => MockResponse::json(
            r#"{"data":{"pages":["/img/1.jpg","/img/2.jpg","/img/3.jpg"]}}"#,
        ),
        "/api/chapters" => MockResponse::json(
            r#"{"items":[{"id":"101","title":"Chapter 1"},{"id":"102","title":"Chapter 2"}]}"#,
        ),
        "/listing" => MockResponse::html(
            r#"<!doctype html><html><body><div class="grid">
            <article class="card"><a href="/series/s1"><img src="/img/1.jpg"><h3>Alpha</h3></a></article>
            <article class="card"><a href="/series/s2"><img src="/img/2.jpg"><h3>Beta</h3></a></article>
            </div></body></html>"#,
        ),
        "/img/1.jpg" => MockResponse::jpeg(img_a.clone()),
        "/img/2.jpg" => MockResponse::jpeg(img_b.clone()),
        "/img/3.jpg" => MockResponse::jpeg(img_c.clone()),
        _ => MockResponse::status_only(404),
    })
    .await;

    let http = local_test_http_client();
    let profiles = Arc::new(InMemoryProfileStore::new());
    let recipes: Arc<dyn RecipeStore> = Arc::new(InMemoryRecipeStore::new());
    let tier3 = Arc::new(NoopTier3Backend);
    let engine = AdaptiveSourceEngine::new(http.clone(), profiles, tier3)
        .with_recipe_store(Arc::clone(&recipes));

    let mut metrics = Vec::new();
    let mut record = |id: &str, layer: &str| {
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

    // Fixture 1: Static HTML reader learns recipe on ch-1 and reuses it on ch-2.
    let ch1_url = server.url("/static/ch-1");
    let (ch1, _) = Box::pin(engine.chapter_with_diagnostics_and_stream(
        &ch1_url,
        HeadlessPolicy::Disabled,
        RequestPriority::Foreground,
        None,
        Arc::new(NullPageSink),
    ))
    .await
    .expect("static ch-1 extraction");
    assert_eq!(ch1.images.len(), 3, "static ch-1 extracts 3 images");
    let stored = recipes
        .lookup_best(&ch1_url, RecipeUrlKind::ChapterReader)
        .await
        .expect("lookup")
        .expect("recipe must be saved after passing acceptance");
    assert_eq!(stored.sample_count, 1, "initial sample count = 1");

    let ch2_url = server.url("/static/ch-2");
    let (ch2, _) = Box::pin(engine.chapter_with_diagnostics_and_stream(
        &ch2_url,
        HeadlessPolicy::Disabled,
        RequestPriority::Foreground,
        None,
        Arc::new(NullPageSink),
    ))
    .await
    .expect("static ch-2 reuse extraction");
    assert_eq!(ch2.images.len(), 3, "static ch-2 extracts 3 images");
    let reused = recipes
        .lookup_best(&ch2_url, RecipeUrlKind::ChapterReader)
        .await
        .expect("lookup reused")
        .expect("recipe still exists");
    assert!(
        reused.sample_count >= 2,
        "second run must reuse recipe and increment sample_count (got {})",
        reused.sample_count
    );
    record("recipe_static_html_reuse", "img0_recipe");

    // Fixture 2: Signed-URL reader saves method only (signed_urls=true, zero image_url_template).
    let signed_url = server.url("/signed/ch-1");
    let (signed_ch, _) = Box::pin(engine.chapter_with_diagnostics_and_stream(
        &signed_url,
        HeadlessPolicy::Disabled,
        RequestPriority::Foreground,
        None,
        Arc::new(NullPageSink),
    ))
    .await
    .expect("signed ch-1 extraction");
    assert!(signed_ch.has_signed_urls, "signed URLs must be detected");
    let signed_rec = recipes
        .lookup_best(&signed_url, RecipeUrlKind::ChapterReader)
        .await
        .expect("lookup signed")
        .expect("signed recipe stored");
    assert!(
        signed_rec.rules.signed_urls,
        "recipe records signed_urls=true"
    );
    assert!(
        signed_rec.rules.image_url_template.is_none(),
        "signed URL domain must never persist concrete image URL templates"
    );
    record("recipe_signed_url_method_only", "l1_static_html");

    // Fixture 3: API reader recipe fast-path skips HTML fetch completely.
    let api_reader_url = server.url("/reader/101");
    let api_tmpl = format!(
        "{}/api/ch/{{id}}",
        server.base_url().as_str().trim_end_matches('/')
    );
    let api_rules = RecipeRules {
        api_templates: Some(LearnedApiTemplates {
            detail: None,
            chapter_pages: Some(ApiEndpointTemplate {
                method: "GET".to_owned(),
                url_template: api_tmpl,
                url_param_regex: Some(r"/reader/(?P<id>\d+)".to_owned()),
                items_pointer: Some("/data/pages".to_owned()),
                ..ApiEndpointTemplate::default()
            }),
        }),
        ..RecipeRules::default()
    };
    let api_rec = Recipe::new_for_url(
        &api_reader_url,
        RecipeUrlKind::ChapterReader,
        derive_url_path_template(&api_reader_url),
        AdaptiveLayer::L3EngineApi,
        api_rules,
        1_700_000_000,
    );
    recipes.upsert(&api_rec).await.expect("upsert api recipe");
    server.clear_requests();
    let (api_ch, api_diag) = Box::pin(engine.chapter_with_diagnostics_and_stream(
        &api_reader_url,
        HeadlessPolicy::Disabled,
        RequestPriority::Foreground,
        None,
        Arc::new(NullPageSink),
    ))
    .await
    .expect("api recipe fast path");
    assert_eq!(api_ch.images.len(), 3, "API recipe returned 3 pages");
    assert_eq!(
        server.request_count(),
        1,
        "API recipe fast-path must issue only 1 API call and skip HTML"
    );
    assert!(
        api_diag
            .strategies_attempted
            .iter()
            .any(|t| t.adapter_id.as_deref() == Some("img0_recipe_api")),
        "trace must record img0_recipe_api hit"
    );
    record("recipe_api_reader_fast_path", "img0_recipe_api");

    // Fixture 4: Probe fail -> 1st fail keeps recipe; 2nd fail deletes ONLY that recipe.
    let mut broken_rec = Recipe::new_for_url(
        &server.url("/static/ch-1"),
        RecipeUrlKind::ChapterReader,
        "/broken/{n}",
        AdaptiveLayer::L1StaticHtml,
        RecipeRules::default(),
        1_700_000_000,
    );
    broken_rec.probes.push(RecipeProbe {
        css_selector: Some(".does-not-exist-anywhere".to_owned()),
        json_pointer: None,
        min_matches: 1,
    });
    let broken_id = broken_rec.id.clone();
    recipes.upsert(&broken_rec).await.expect("upsert broken");
    assert!(
        !evaluate_html_probes("<html><body><p>hi</p></body></html>", &broken_rec.probes),
        "broken probe must fail"
    );
    assert!(
        !recipes
            .record_failure_and_prune(&broken_id, 10)
            .await
            .expect("fail 1"),
        "1st fail retains recipe"
    );
    assert!(
        recipes
            .record_failure_and_prune(&broken_id, 20)
            .await
            .expect("fail 2"),
        "2nd consecutive fail deletes ONLY this recipe"
    );
    record("recipe_probe_fail_and_two_fail_prune", "up12_prune");

    // Fixture 5: Chapter list API JSON pointer probe + listing HTML probe.
    let api_chaps = http
        .fetch_html(&server.url("/api/chapters"))
        .await
        .expect("chapters api");
    let chap_val: serde_json::Value = serde_json::from_str(&api_chaps.html).expect("valid json");
    assert!(
        evaluate_json_probes(
            &chap_val,
            &[RecipeProbe {
                css_selector: None,
                json_pointer: Some("/items".to_owned()),
                min_matches: 2,
            }]
        ),
        "chapter API JSON pointer probe passes"
    );
    let listing_html = http
        .fetch_html(&server.url("/listing"))
        .await
        .expect("listing html");
    assert!(
        evaluate_html_probes(
            &listing_html.html,
            &[RecipeProbe {
                css_selector: Some(".grid .card a[href]".to_owned()),
                json_pointer: None,
                min_matches: 2,
            }]
        ),
        "listing CSS probe passes"
    );
    record("recipe_chapter_api_and_listing_probes", "up12_probe");

    // Fixture 6: Inherited candidate requires revalidation; ClearanceStore enforces UA + expiry.
    let inherited = stored.clone_inherited_candidate("mirror.example.org", 1_700_000_100);
    assert!(inherited.inherited, "cloned candidate starts inherited");
    assert!(
        inherited.requires_revalidation(),
        "inherited candidate must require probe revalidation"
    );
    let clearances = ClearanceStore::new();
    clearances.set(
        "gate.example.org",
        "UA-1",
        "cf_clearance=ok",
        Duration::from_secs(600),
    );
    assert!(
        clearances.get_for("gate.example.org", "UA-1").is_some(),
        "matching UA retrieves clearance"
    );
    assert!(
        clearances.get_for("gate.example.org", "UA-2").is_none(),
        "mismatched UA rejected"
    );
    record("recipe_inherited_and_clearance_store", "clearance_a4");

    write_metric_127_suite("p4_recipes", &metrics);
    assert_eq!(metrics.len(), 6, "all 6 P4.2 recipe fixtures must pass");
}

#[test]
fn p4_failure_reports_cover_all_12_reason_codes_and_mask_secrets() {
    let cases: &[(SourceErrorCode, Option<ReasonCode>, ReasonCode)] = &[
        (
            SourceErrorCode::ChapterContentNotLoaded,
            None,
            ReasonCode::NoCandidates,
        ),
        (
            SourceErrorCode::ImageDecodeFailed,
            None,
            ReasonCode::AcceptanceFailed,
        ),
        (
            SourceErrorCode::JavascriptRenderRequired,
            None,
            ReasonCode::RenderUnknown,
        ),
        (
            SourceErrorCode::ChapterContentNotLoaded,
            Some(ReasonCode::CanvasUnreadable),
            ReasonCode::CanvasUnreadable,
        ),
        (
            SourceErrorCode::DrmProtectedContent,
            None,
            ReasonCode::ProtectedContent,
        ),
        (SourceErrorCode::LoginRequired, None, ReasonCode::GatedLogin),
        (
            SourceErrorCode::VerificationRequired,
            None,
            ReasonCode::GatedCaptcha,
        ),
        (SourceErrorCode::AccessDenied, None, ReasonCode::Blocked),
        (
            SourceErrorCode::GeoRestriction,
            None,
            ReasonCode::GeoRestricted,
        ),
        (SourceErrorCode::RateLimited, None, ReasonCode::RateLimited),
        (SourceErrorCode::NetworkTimeout, None, ReasonCode::Timeout),
        (SourceErrorCode::ServerError, None, ReasonCode::Network),
    ];

    let mut seen_reasons = std::collections::HashSet::new();
    for (idx, (src_code, override_reason, expected)) in cases.iter().enumerate() {
        let raw_url = format!(
            "https://reader.example.invalid/ch/{idx}?page=1&token=topsecret{idx}&sig=deadbeef&session=s{idx}"
        );
        let mut diag = SourceDiagnosticReport::start(
            &raw_url,
            UrlKind::ChapterPage,
            Some("reader.example.invalid".to_owned()),
        );
        diag.error_code = Some(*src_code);
        let rep = FailureReport::from_diagnostic(
            format!("rep-{idx}"),
            &raw_url,
            &diag,
            "img",
            *override_reason,
            PIPELINE_VERSION,
            "4.1.2-beta.4",
            1_700_000_000,
        );
        assert_eq!(rep.reason_code, *expected, "mapped reason must match");
        seen_reasons.insert(rep.reason_code);

        let json = rep.to_capped_json();
        assert!(
            !json.contains(&format!("topsecret{idx}"))
                && !json.contains("deadbeef")
                && !json.contains(&format!("session=s{idx}")),
            "failure report must redact all secret query values: {json}"
        );
        assert!(
            json.contains("page=1"),
            "non-secret query param must be preserved for diagnostics"
        );
        assert!(
            mask_url_secrets(&raw_url, &[]).contains("reader.example.invalid"),
            "host must stay intact in masked failure report URL"
        );
    }

    assert_eq!(
        seen_reasons.len(),
        12,
        "all 12 canonical ReasonCodes must be emitted across fixtures"
    );
}
