//! P10 Content-Signal Mirror Suggestions (A11, Part 12.5)
//! 6 source-pair suite:
//! - 3 negative pairs (identical CMS structure / completely unrelated content -> 0 false positives!)
//! - 3 positive pairs (same catalog content across distinct domains -> 3/3 hits >= 0.80!)

mod support;

use std::collections::BTreeMap;
use std::time::Instant;

use mangacore::{
    MAX_MIRROR_COMPARE_SERIES, MIRROR_SUGGESTION_THRESHOLD, SeriesMirrorSample,
    compute_cover_dhash, normalize_mirror_title, score_mirror_candidate_pair,
};

use support::{Metric127Fixture, generate_test_png, write_metric_127_suite};

fn sample_series(
    slug: &str,
    title: &str,
    chapters: u32,
    latest: f32,
    cover_seed: u8,
) -> SeriesMirrorSample {
    let png = generate_test_png(120, 180, cover_seed);
    SeriesMirrorSample {
        slug: slug.to_owned(),
        title: title.to_owned(),
        chapter_count: Some(chapters),
        latest_chapter: Some(latest),
        cover_dhash: compute_cover_dhash(&png),
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "runs all 6 P10 negative and positive mirror source-pair scenarios"
)]
fn p10_mirror_content_signals_six_pairs() {
    let started = Instant::now();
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

    assert_eq!(
        normalize_mirror_title("Hành Động: Phần II!"),
        "hanh dong phan ii"
    );

    // --- 3 NEGATIVE PAIRS: Same CMS DOM skeleton, completely different content -> 0/3 false positives ---
    let neg1_a = vec![
        sample_series("cyber-knight", "Cyber Knight", 50, 50.0, 11),
        sample_series("star-drifter", "Star Drifter", 32, 32.0, 22),
        sample_series("iron-alchemist", "Iron Alchemist", 110, 110.0, 33),
        sample_series("lunar-garden", "Lunar Garden", 18, 18.0, 44),
    ];
    let neg1_b = vec![
        sample_series("baking-academy", "Baking Academy", 12, 12.0, 91),
        sample_series("ocean-chronicles", "Ocean Chronicles", 74, 74.0, 92),
        sample_series("winter-sonata", "Winter Sonata", 25, 25.0, 93),
        sample_series("forest-cat", "Forest Cat", 9, 9.0, 94),
    ];
    let r_neg1 = score_mirror_candidate_pair(&neg1_a, &neg1_b);
    assert!(
        !r_neg1.should_suggest && r_neg1.score < 0.2,
        "neg pair 1 must not suggest"
    );
    push_ok("p10_neg_01_same_cms_unrelated_en", "mirror_reject");

    // Negative pair 2: 1 overlapping popular title out of 5 -> still NOT mirrors!
    let neg2_a = vec![
        sample_series("common-hit", "Common Hit", 100, 100.0, 15),
        sample_series("alpha-story", "Alpha Story", 20, 20.0, 16),
        sample_series("beta-story", "Beta Story", 40, 40.0, 17),
        sample_series("gamma-story", "Gamma Story", 60, 60.0, 18),
        sample_series("delta-story", "Delta Story", 80, 80.0, 19),
    ];
    let neg2_b = vec![
        sample_series("common-hit", "Common Hit", 45, 45.0, 15),
        sample_series("epsilon-tale", "Epsilon Tale", 10, 10.0, 81),
        sample_series("zeta-tale", "Zeta Tale", 15, 15.0, 82),
        sample_series("eta-tale", "Eta Tale", 25, 25.0, 83),
        sample_series("theta-tale", "Theta Tale", 30, 30.0, 84),
    ];
    let r_neg2 = score_mirror_candidate_pair(&neg2_a, &neg2_b);
    assert!(
        !r_neg2.should_suggest,
        "neg pair 2 with single shared series must not suggest"
    );
    push_ok("p10_neg_02_single_overlap_rejected", "mirror_reject");

    // Negative pair 3: Multilingual unrelated catalogs sharing same CMS
    let neg3_a = vec![
        sample_series("kiem-si-bau-troi", "Kiếm Sĩ Bầu Trời", 90, 90.0, 51),
        sample_series("huyen-thoai-rong", "Huyền Thoại Rồng", 42, 42.0, 52),
        sample_series("vuong-quoc-phep", "Vương Quốc Phép", 64, 64.0, 53),
    ];
    let neg3_b = vec![
        sample_series("thanh-pho-mua", "Thành Phố Mưa", 15, 15.0, 61),
        sample_series("nhat-ky-hoc-duong", "Nhật Ký Học Đường", 28, 28.0, 62),
        sample_series("tiem-tra-chieu", "Tiệm Trà Chiều", 33, 33.0, 63),
    ];
    let r_neg3 = score_mirror_candidate_pair(&neg3_a, &neg3_b);
    assert!(
        !r_neg3.should_suggest && r_neg3.score < 0.2,
        "neg pair 3 must not suggest"
    );
    push_ok("p10_neg_03_same_cms_unrelated_vi", "mirror_reject");

    // --- 3 POSITIVE PAIRS: Same content across different domains -> 3/3 hits >= 0.80 ---
    // Positive pair 1: Identical slugs/titles/covers, chapter count within 5%
    let pos1_a = vec![
        sample_series("crimson-blade", "Crimson Blade", 100, 100.0, 11),
        sample_series("silver-horizon", "Silver Horizon", 50, 50.0, 22),
        sample_series("echo-garden", "Echo Garden", 40, 40.0, 33),
        sample_series("phantom-clock", "Phantom Clock", 80, 80.0, 44),
    ];
    let pos1_b = vec![
        sample_series("crimson-blade-991", "Crimson Blade!", 99, 99.0, 11),
        sample_series("silver-horizon-442", "Silver Horizon", 50, 50.0, 22),
        sample_series("echo-garden-108", "Echo Garden", 41, 41.0, 33),
        sample_series("phantom-clock-550", "Phantom Clock", 80, 80.0, 44),
    ];
    let r_pos1 = score_mirror_candidate_pair(&pos1_a, &pos1_b);
    assert!(
        r_pos1.should_suggest && r_pos1.score >= MIRROR_SUGGESTION_THRESHOLD,
        "pos pair 1 must suggest >= 0.80 (got {:.3})",
        r_pos1.score
    );
    push_ok("p10_pos_01_id_suffixed_mirrors", "mirror_suggest");

    // Positive pair 2: Vietnamese diacritic/punctuation variants on mirrored catalog
    let pos2_a = vec![
        sample_series("dai-vuong-tha-mang", "Đại Vương Tha Mạng", 300, 300.0, 71),
        sample_series("tu-tien-gia", "Tu Tiên Giả", 120, 120.0, 72),
        sample_series("hoc-vien-anh-hung", "Học Viện Anh Hùng", 200, 200.0, 73),
        sample_series("nguoi-gac-dem", "Người Gác Đêm", 60, 60.0, 74),
    ];
    let pos2_b = vec![
        sample_series("dai-vuong-tha-mang", "Dai Vuong Tha Mang", 298, 298.0, 71),
        sample_series("tu-tien-gia", "Tu Tien Gia!", 120, 120.0, 72),
        sample_series("hoc-vien-anh-hung", "Học Viện Anh Hùng", 199, 199.0, 73),
        sample_series("nguoi-gac-dem", "Nguoi Gac Dem", 60, 60.0, 74),
    ];
    let r_pos2 = score_mirror_candidate_pair(&pos2_a, &pos2_b);
    assert!(
        r_pos2.should_suggest && r_pos2.score >= MIRROR_SUGGESTION_THRESHOLD,
        "pos pair 2 must suggest >= 0.80 (got {:.3})",
        r_pos2.score
    );
    push_ok("p10_pos_02_multilingual_diacritics", "mirror_suggest");

    // Positive pair 3: Large catalog > 20 series -> respects MAX_MIRROR_COMPARE_SERIES (20) cap!
    let mut pos3_a = Vec::new();
    let mut pos3_b = Vec::new();
    for i in 1..=35_u32 {
        let seed = u8::try_from((i * 7) % 250).unwrap_or(1);
        pos3_a.push(sample_series(
            &format!("series-slug-{i}"),
            &format!("Series Title {i}"),
            40 + i,
            f32::from(u16::try_from(40 + i).unwrap_or(40)),
            seed,
        ));
        pos3_b.push(sample_series(
            &format!("series-slug-{i}"),
            &format!("Series Title {i}"),
            40 + i,
            f32::from(u16::try_from(40 + i).unwrap_or(40)),
            seed,
        ));
    }
    let r_pos3 = score_mirror_candidate_pair(&pos3_a, &pos3_b);
    assert_eq!(r_pos3.signals.samples_compared, MAX_MIRROR_COMPARE_SERIES);
    assert!(r_pos3.should_suggest && r_pos3.score >= 0.99);
    push_ok("p10_pos_03_capped_at_20_series", "mirror_suggest");

    write_metric_127_suite("p10_mirrors", &metrics);
    assert_eq!(metrics.len(), 6, "all 6 P10 mirror pairs must pass");
}
