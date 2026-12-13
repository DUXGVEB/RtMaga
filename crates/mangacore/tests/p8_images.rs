//! P8 Image Layers Tuning (UP5 hold-out & boundary, UP6 placeholder/hotlink/64KB JPEG,
//! UP7 gallop+binary search <= 25 reqs on 200 pages, 13.7 signed re-acquire, Part 9 atomic NFC).
//! 8-fixture loopback mock suite.

mod support;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use mangacore::{
    PageImage, RefererPolicy, TemplateValidationKind, download_signed_chapter_with_reacquire,
    filter_pages_with_up6_probes, format_nfc_safe_segment, format_zero_padded_page_filename,
    has_expiring_signature, learn_template_from_two_chapters, probe_l6_url_sequence_gallop,
    validate_template_holdout_and_boundary, write_page_file_atomic,
};

use support::{
    Metric127Fixture, MockResponse, MockServer, generate_test_jpeg, generate_test_png,
    local_test_http_client, write_metric_127_suite,
};

/// Generates a valid JPEG with an oversized 20 KiB APP1 EXIF padding block placed before SOF0 so
/// that an initial 16 KiB HTTP Range fetch fails dimension parsing and forces the UP6 64 KiB retry!
fn generate_oversized_exif_jpeg(width: u32, height: u32) -> Vec<u8> {
    let base_jpeg = generate_test_jpeg(width, height, 42);
    // Insert a 20,000-byte APP1 marker (0xFF 0xE1 <len_be> <payload>) immediately after SOI (0xFF 0xD8).
    let exif_payload_len: u16 = 20_000;
    let marker_len = exif_payload_len + 2;
    let mut out = Vec::with_capacity(base_jpeg.len() + usize::from(marker_len) + 2);
    out.extend_from_slice(&base_jpeg[..2]); // SOI
    out.push(0xFF);
    out.push(0xE1);
    out.extend_from_slice(&marker_len.to_be_bytes());
    out.resize(out.len() + usize::from(exif_payload_len), 0x45);
    out.extend_from_slice(&base_jpeg[2..]);
    out
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "runs all 8 P8 image layer mock fixtures (UP5, UP6, UP7 200-page <= 25 reqs, 13.7, Part 9)"
)]
async fn p8_image_layers_eight_fixtures() {
    let started = Instant::now();

    let png_800 = Arc::new(generate_test_png(800, 1200, 11));
    let png_800_b = Arc::new(generate_test_png(800, 1200, 29));
    let png_800_c = Arc::new(generate_test_png(800, 1200, 53));
    let placeholder_png = Arc::new(generate_test_png(800, 1200, 200));
    let exif_jpeg = Arc::new(generate_oversized_exif_jpeg(800, 1100));
    let tiny_redirect_png = Arc::new(generate_test_png(64, 64, 9));

    let p_a = Arc::clone(&png_800);
    let p_b = Arc::clone(&png_800_b);
    let p_c = Arc::clone(&png_800_c);
    let p_ph = Arc::clone(&placeholder_png);
    let p_exif = Arc::clone(&exif_jpeg);
    let p_tiny = Arc::clone(&tiny_redirect_png);

    let server = MockServer::start(move |req| {
        let path = req.path.as_str();
        let query = req.query.as_deref();
        let range = req.header("range").map(str::to_owned);

        let slice_for_range = |full: &[u8], content_type: &str| -> MockResponse {
            if let Some(r) = range.as_deref().and_then(|s| s.strip_prefix("bytes=0-"))
                && let Ok(end) = r.parse::<usize>()
            {
                let cut = (end + 1).min(full.len());
                return MockResponse {
                    status: 206,
                    headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
                    body: full[..cut].to_vec(),
                };
            }
            MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), content_type.to_owned())],
                body: full.to_vec(),
            }
        };

        // Fixture 8: 200-page chapter (`/ch200/001.png` .. `/ch200/200.png`)
        if let Some(num_str) = path
            .strip_prefix("/ch200/")
            .and_then(|s| s.strip_suffix(".png"))
            && num_str.len() == 3
            && let Ok(n) = num_str.parse::<u32>()
            && (1..=200).contains(&n)
        {
            return slice_for_range(&p_a, "image/png");
        }

        // Fixture 1a: Padded 001..=005 (`/pad/001.png` .. `/pad/005.png`)
        if let Some(num_str) = path
            .strip_prefix("/pad/")
            .and_then(|s| s.strip_suffix(".png"))
            && num_str.len() == 3
            && let Ok(n) = num_str.parse::<u32>()
            && (1..=5).contains(&n)
        {
            return slice_for_range(&p_a, "image/png");
        }
        // Fixture 1b: Unpadded 1..=4 (`/unpad/1.png` .. `/unpad/4.png`)
        if let Some(num_str) = path
            .strip_prefix("/unpad/")
            .and_then(|s| s.strip_suffix(".png"))
            && num_str.len() == 1
            && let Ok(n) = num_str.parse::<u32>()
            && (1..=4).contains(&n)
        {
            return slice_for_range(&p_a, "image/png");
        }

        // Fixture 2: Mixed extensions (`/mix/01.jpg`, `/mix/02.png`, `/mix/03.jpeg`)
        match path {
            "/mix/01.jpg" | "/mix/03.jpeg" => return slice_for_range(&p_exif, "image/jpeg"),
            "/mix/02.png" | "/ph/1.png" | "/gap/1.png" | "/gap/2.png" | "/gap/3.png"
            | "/gap/5.png" | "/gap/6.png" => return slice_for_range(&p_a, "image/png"),
            // Fixture 3: Repeated placeholder on slots 2, 3, 4 + real distinct page on 5 + tiny generic on 6
            "/ph/2.png" | "/ph/3.png" | "/ph/4.png" => return slice_for_range(&p_ph, "image/png"),
            "/ph/5.png" => return slice_for_range(&p_b, "image/png"),
            "/ph/6.png" => return slice_for_range(&p_tiny, "image/png"),
            // Fixture 4: Hotlink requires Origin-only Referer + serves oversized EXIF JPEG (requires 64 KiB Range!)
            "/hotlink/1.jpg" | "/hotlink/2.jpg" => {
                let referer = req.header("referer").unwrap_or("");
                if referer.contains("/chapter/42") {
                    return MockResponse::status_only(403);
                }
                if referer.starts_with("http://127.0.0.1:") {
                    return slice_for_range(&p_exif, "image/jpeg");
                }
                return MockResponse::status_only(403);
            }
            // Fixture 5: Signed URLs (`sig=v1` works on page 1, expires 403 on page 2; `sig=v2` works on all 3)
            "/signed/1.png" => {
                return if query == Some("token=v1") || query == Some("token=v2") {
                    slice_for_range(&p_a, "image/png")
                } else {
                    MockResponse::status_only(403)
                };
            }
            "/signed/2.png" => {
                return if query == Some("token=v2") {
                    slice_for_range(&p_b, "image/png")
                } else {
                    MockResponse::status_only(403)
                };
            }
            "/signed/3.png" => {
                return if query == Some("token=v2") {
                    slice_for_range(&p_c, "image/png")
                } else {
                    MockResponse::status_only(410)
                };
            }
            // Fixture 7: UP5 template validation — valid ch-12 has pages 001..=005;
            // bad-lower has 000 valid; bad-upper has 006 valid; bad-holdout misses 004.
            _ => {}
        }

        if let Some(rest) = path.strip_prefix("/tpl/") {
            let parts: Vec<&str> = rest.split('/').collect();
            if parts.len() == 2
                && let Some(num_str) = parts[1].strip_suffix(".png")
                && let Ok(n) = num_str.parse::<u32>()
            {
                let ok = match parts[0] {
                    "ch-12" => (1..=5).contains(&n),
                    "bad-lower" => n <= 5, // page 0 exists -> MUST reject!
                    "bad-upper" => (1..=6).contains(&n), // page 6 exists -> MUST reject!
                    "bad-holdout" => matches!(n, 1 | 2 | 3 | 5), // hold-out 4 missing -> MUST reject!
                    _ => false,
                };
                if ok {
                    return slice_for_range(&p_a, "image/png");
                }
            }
        }

        MockResponse::status_only(404)
    })
    .await;

    let http = local_test_http_client();
    let referer = server.url("/chapter/42");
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

    // 1. Padded and unpadded numbered images
    let r1a =
        probe_l6_url_sequence_gallop(&http, &server.url("/pad/001.png"), &referer, None).await;
    assert_eq!(r1a.pages.len(), 5, "padded 001..=005 discovered");
    let r1b =
        probe_l6_url_sequence_gallop(&http, &server.url("/unpad/1.png"), &referer, None).await;
    assert_eq!(r1b.pages.len(), 4, "unpadded 1..=4 discovered");
    push_ok("p8_01_padded_and_unpadded", "up7_gallop");

    // 2. Mixed extensions (jpg / png / jpeg)
    let r2 = probe_l6_url_sequence_gallop(&http, &server.url("/mix/01.jpg"), &referer, None).await;
    assert_eq!(
        r2.pages.len(),
        3,
        "mixed extensions 01.jpg, 02.png, 03.jpeg all discovered"
    );
    push_ok("p8_02_mixed_extensions", "up7_ext_fallback");

    // 3. Repeated placeholder hash (>= 3 slots) + tiny 64x64 redirect rejected by UP6
    let ph_pages: Vec<PageImage> = (1..=6)
        .map(|i| {
            PageImage::simple(
                server.url(&format!("/ph/{i}.png")),
                Vec::new(),
                referer.clone(),
            )
        })
        .collect();
    let (kept3, _, rejected3) = filter_pages_with_up6_probes(&http, ph_pages, &referer, None).await;
    assert_eq!(
        rejected3, 3,
        "3 identical placeholder slots rejected by first-16KB hash"
    );
    assert_eq!(
        kept3.len(),
        2,
        "only real pages 1 and 5 survive (tiny page 6 also dropped)"
    );
    push_ok("p8_03_placeholder_and_tiny_rejected", "up6_placeholder");

    // 4. Hotlink Referer ladder (PageUrl 403 -> Origin 200) + 64 KiB JPEG EXIF header retry
    let hot_pages = vec![
        PageImage::simple(server.url("/hotlink/1.jpg"), Vec::new(), referer.clone()),
        PageImage::simple(server.url("/hotlink/2.jpg"), Vec::new(), referer.clone()),
    ];
    let (kept4, win_ref, _) = filter_pages_with_up6_probes(&http, hot_pages, &referer, None).await;
    assert_eq!(
        kept4.len(),
        2,
        "64 KiB JPEG retry parses oversized EXIF JPEG dimensions"
    );
    assert_eq!(
        win_ref,
        Some(RefererPolicy::Origin),
        "hotlink ladder selects Origin referer"
    );
    assert_eq!(kept4[0].width, Some(800));
    push_ok("p8_04_hotlink_and_64kb_jpeg", "up6_hotlink");

    // 5. Expiring signed URLs mid-chapter -> re-acquired <= 2 times, template learning disabled (13.7)
    let signed_v1 = vec![
        server.url("/signed/1.png?token=v1"),
        server.url("/signed/2.png?token=v1"),
        server.url("/signed/3.png?token=v1"),
    ];
    assert!(signed_v1.iter().all(has_expiring_signature));
    let signed_v2 = vec![
        server.url("/signed/1.png?token=v2"),
        server.url("/signed/2.png?token=v2"),
        server.url("/signed/3.png?token=v2"),
    ];
    let reacquire_calls = Arc::new(AtomicUsize::new(0));
    let reacquire_calls_c = Arc::clone(&reacquire_calls);
    let (downloaded5, reacq_cnt) =
        download_signed_chapter_with_reacquire(&http, signed_v1, &referer, move || {
            let calls = Arc::clone(&reacquire_calls_c);
            let fresh = signed_v2.clone();
            async move {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(fresh)
            }
        })
        .await
        .expect("signed URL reacquire succeeds");
    assert_eq!(downloaded5.len(), 3);
    assert_eq!(reacq_cnt, 1);
    assert_eq!(reacquire_calls.load(Ordering::Relaxed), 1);
    push_ok("p8_05_signed_url_reacquire", "signed_reacquire");

    // 6. Gapped chapter (1, 2, 3, [4 missing], 5, 6)
    let r6 = probe_l6_url_sequence_gallop(&http, &server.url("/gap/1.png"), &referer, None).await;
    assert_eq!(r6.pages.len(), 5, "all 5 non-gap pages recovered cleanly");
    push_ok("p8_06_gapped_chapter", "up7_gap_fallback");

    // 7. UP5 hold-out & 3/3 boundary rejections + Part 9 atomic file write/resume & NFC zero-pad naming
    let ch1 = vec![
        server.url("/tpl/ch-10/001.png"),
        server.url("/tpl/ch-10/002.png"),
    ];
    let ch2 = vec![
        server.url("/tpl/ch-11/001.png"),
        server.url("/tpl/ch-11/002.png"),
    ];
    let mut tpl =
        learn_template_from_two_chapters("ch-10", &ch1, "ch-11", &ch2).expect("template inferred");
    let v_ok = validate_template_holdout_and_boundary(
        &http,
        &mut tpl,
        "ch-12",
        &[2, 3, 4],
        5,
        Some(&referer),
        None,
        TemplateValidationKind::Image,
    )
    .await;
    assert!(v_ok.accepted && (v_ok.confidence - 1.0).abs() < f32::EPSILON);

    let v_bad_lower = validate_template_holdout_and_boundary(
        &http,
        &mut tpl,
        "bad-lower",
        &[2, 3, 4],
        5,
        Some(&referer),
        None,
        TemplateValidationKind::Image,
    )
    .await;
    assert!(
        !v_bad_lower.accepted && !v_bad_lower.boundary_below_rejected,
        "bad lower boundary rejected #1"
    );

    let v_bad_upper = validate_template_holdout_and_boundary(
        &http,
        &mut tpl,
        "bad-upper",
        &[2, 3, 4],
        5,
        Some(&referer),
        None,
        TemplateValidationKind::Image,
    )
    .await;
    assert!(
        !v_bad_upper.accepted && !v_bad_upper.boundary_above_rejected,
        "bad upper boundary rejected #2"
    );

    let v_bad_holdout = validate_template_holdout_and_boundary(
        &http,
        &mut tpl,
        "bad-holdout",
        &[2, 3, 4],
        5,
        Some(&referer),
        None,
        TemplateValidationKind::Image,
    )
    .await;
    assert!(!v_bad_holdout.accepted, "failed hold-out rejected #3");
    assert!(
        tpl.consecutive_failures >= 2,
        "consecutive failures tracked for invalidation"
    );

    // Part 9 + 13.11: NFC naming, zero-padded page filename, atomic write + resume skip
    let nfd_name = "e\u{0301}/unsafe:name";
    let safe_seg = format_nfc_safe_segment(nfd_name);
    assert_eq!(
        safe_seg, "\u{00e9}_unsafe_name",
        "NFC normalized and sanitized"
    );
    assert_eq!(format_zero_padded_page_filename(7, 200, "JPG"), "007.jpg");
    let tmp_dir = std::env::temp_dir().join(format!("rtmaga_p8_atomic_{}", std::process::id()));
    let page_file = tmp_dir.join("001.png");
    let wrote_first = write_page_file_atomic(&page_file, &png_800).expect("atomic write");
    let wrote_second = write_page_file_atomic(&page_file, &png_800).expect("resume skip");
    assert!(
        wrote_first && !wrote_second,
        "atomic write succeeds then resume skips existing file"
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
    push_ok("p8_07_up5_boundaries_and_atomic_storage", "up5_boundary");

    // 8. 200-page chapter via UP7 gallop+binary search -> MUST use <= 25 HTTP requests!
    server.clear_requests();
    let r8 =
        probe_l6_url_sequence_gallop(&http, &server.url("/ch200/001.png"), &referer, None).await;
    let total_reqs = server.request_count();
    assert_eq!(r8.pages.len(), 200, "all 200 pages discovered");
    assert!(
        total_reqs <= 25 && r8.probe_requests <= 25,
        "UP7 on 200-page chapter MUST use <= 25 requests (actual server={total_reqs}, reported={})",
        r8.probe_requests
    );
    push_ok("p8_08_up7_200_pages_under_25_reqs", "up7_gallop");

    write_metric_127_suite("p8_images", &metrics);
    assert_eq!(metrics.len(), 8, "all 8 P8 image fixtures must pass");
}
