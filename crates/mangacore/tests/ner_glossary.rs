use std::path::Path;

use mangacore::ai_translate::glossary::{
    GlossaryEntry, GlossaryLockState, UserGlossaryEdit, apply_page_glossary_placeholders,
    apply_user_glossary_edit, build_missing_glossary_retry_hint, page_glossary_to_terms,
    restore_page_glossary_placeholders, select_page_glossary, update_glossary, verify_translation,
};
use mangacore::ai_translate::hepburn::reading_to_hepburn;
use mangacore::ai_translate::ner::{
    DetectedEntity, EntityType, TokenPrediction, decode_bio_entities, dialogue_to_ner_input,
    find_entities_rule_baseline, slice_code_points,
};
use mangacore::ai_translate::providers::{CompactPromptInput, build_compact_llm_payload_with_hint};
use mangacore::ai_translate::render_json::{
    RenderCompileOptions, attach_glossary_warnings, compile_page_render_json,
};
use mangacore::ai_translate::unigram_tokenizer::UnigramTokenizer;
use mangacore::ai_translate::{
    AI_PIPELINE_SCHEMA_VERSION, BubbleKind, DialogueExtractJson, DialogueItem, ReadingDirection,
    TextDirection, TranslatedDialogueJson, TranslatedDialogueLine, TranslationStyle,
};

fn sample_dialogue(bubbles: &[(u16, &str)]) -> DialogueExtractJson {
    DialogueExtractJson {
        v: AI_PIPELINE_SCHEMA_VERSION,
        page_hash: "deadbeef01".to_owned(),
        w: 1000,
        h: 1400,
        src_lang: "ja".to_owned(),
        direction: ReadingDirection::Rtl,
        items: bubbles
            .iter()
            .map(|&(id, text)| DialogueItem {
                id,
                kind: BubbleKind::Speech,
                dir: TextDirection::Vertical,
                bbox: [0.1, 0.1, 0.2, 0.3],
                bubble_bbox: None,
                raw: text.to_owned(),
                bg: "#FFFFFF".to_owned(),
                fg: "#111111".to_owned(),
                uniform: true,
            })
            .collect(),
    }
}

#[test]
fn hepburn_converts_hiragana_katakana_sokuon_and_rejects_empty() {
    assert_eq!(
        reading_to_hepburn("たなか たろう").as_deref(),
        Some("Tanaka Tarou")
    );
    assert_eq!(
        reading_to_hepburn("たなかたろう").as_deref(),
        Some("Tanakatarou")
    );
    assert_eq!(reading_to_hepburn("しんいち").as_deref(), Some("Shin'ichi"));
    assert_eq!(reading_to_hepburn("まっちゃ").as_deref(), Some("Matcha"));
    assert_eq!(reading_to_hepburn("さっぽろ").as_deref(), Some("Sapporo"));
    assert_eq!(
        reading_to_hepburn("アレン・ウォーカー").as_deref(),
        Some("Aren Wookaa")
    );
    assert_eq!(reading_to_hepburn(""), None);
    assert_eq!(reading_to_hepburn("   "), None);
    assert_eq!(reading_to_hepburn("Tanaka"), None);
}

#[test]
fn decode_bio_strips_honorifics_only_for_character_and_respects_code_point_offsets() {
    let text = "おい田中太郎さん！翠玉の神殿へ行くぞ！";
    let offsets = vec![
        (0, 0),
        (0, 1),
        (1, 2),
        (2, 4),
        (4, 6),
        (6, 7),
        (7, 8),
        (8, 9),
        (9, 11),
        (11, 12),
        (12, 14),
        (14, 15),
        (0, 0),
    ];
    let preds = vec![
        TokenPrediction {
            label_id: 0,
            score: 0.99,
        },
        TokenPrediction {
            label_id: 0,
            score: 0.98,
        },
        TokenPrediction {
            label_id: 0,
            score: 0.98,
        },
        TokenPrediction {
            label_id: 1,
            score: 0.97,
        },
        TokenPrediction {
            label_id: 2,
            score: 0.96,
        },
        TokenPrediction {
            label_id: 2,
            score: 0.90,
        },
        TokenPrediction {
            label_id: 2,
            score: 0.89,
        },
        TokenPrediction {
            label_id: 0,
            score: 0.99,
        },
        TokenPrediction {
            label_id: 5,
            score: 0.95,
        },
        TokenPrediction {
            label_id: 6,
            score: 0.94,
        },
        TokenPrediction {
            label_id: 6,
            score: 0.93,
        },
        TokenPrediction {
            label_id: 0,
            score: 0.99,
        },
        TokenPrediction {
            label_id: 0,
            score: 0.99,
        },
    ];

    let entities = decode_bio_entities("b1", text, &preds, &offsets);
    assert_eq!(entities.len(), 2, "must emit character and structure");
    assert_eq!(entities[0].source, "田中太郎");
    assert_eq!(entities[0].entity_type, EntityType::Character);
    assert_eq!(entities[0].start, 2);
    assert_eq!(entities[0].end, 6);
    assert_eq!(
        slice_code_points(text, entities[0].start, entities[0].end).as_deref(),
        Some("田中太郎")
    );

    assert_eq!(entities[1].source, "翠玉の神殿");
    assert_eq!(entities[1].entity_type, EntityType::Structure);
    assert_eq!(
        slice_code_points(text, entities[1].start, entities[1].end).as_deref(),
        Some("翠玉の神殿")
    );
}

#[test]
fn decode_bio_splits_on_clause_punctuation() {
    let text = "ルナ、回復魔法まだいけるか？";
    let offsets = vec![(0, 0), (0, 2), (2, 3), (3, 7), (0, 0)];
    let preds = vec![
        TokenPrediction {
            label_id: 0,
            score: 0.99,
        },
        TokenPrediction {
            label_id: 1,
            score: 0.96,
        },
        TokenPrediction {
            label_id: 2,
            score: 0.80,
        },
        TokenPrediction {
            label_id: 2,
            score: 0.70,
        },
        TokenPrediction {
            label_id: 0,
            score: 0.99,
        },
    ];
    let entities = decode_bio_entities("b1", text, &preds, &offsets);
    assert_eq!(entities[0].source, "ルナ");
    assert_eq!(entities[0].start, 0);
    assert_eq!(entities[0].end, 2);
}

#[test]
fn update_glossary_respects_locked_edited_deleted_and_pending_target() {
    let existing = vec![
        GlossaryEntry {
            series_id: "s1".to_owned(),
            source: "田中太郎".to_owned(),
            aliases: vec!["太郎".to_owned()],
            reading: Some("たなか たろう".to_owned()),
            target: Some("Tanaka Tarou".to_owned()),
            entity_type: EntityType::Character,
            locked: true,
            user_edited: true,
        },
        GlossaryEntry {
            series_id: "s1".to_owned(),
            source: "美咲".to_owned(),
            aliases: Vec::new(),
            reading: None,
            target: Some("Misaki Custom".to_owned()),
            entity_type: EntityType::Character,
            locked: false,
            user_edited: true,
        },
    ];
    let deleted = vec!["冒険者".to_owned()];
    let detected = vec![
        DetectedEntity {
            bubble_id: "b1".to_owned(),
            start: 0,
            end: 4,
            source: "田中太郎".to_owned(),
            entity_type: EntityType::Organization,
            score: 0.99,
        },
        DetectedEntity {
            bubble_id: "b1".to_owned(),
            start: 0,
            end: 2,
            source: "太郎".to_owned(),
            entity_type: EntityType::Character,
            score: 0.95,
        },
        DetectedEntity {
            bubble_id: "b2".to_owned(),
            start: 0,
            end: 2,
            source: "美咲".to_owned(),
            entity_type: EntityType::Place,
            score: 0.92,
        },
        DetectedEntity {
            bubble_id: "b3".to_owned(),
            start: 0,
            end: 3,
            source: "冒険者".to_owned(),
            entity_type: EntityType::Character,
            score: 0.94,
        },
        DetectedEntity {
            bubble_id: "b4".to_owned(),
            start: 0,
            end: 4,
            source: "桜丘\n高校".to_owned(),
            entity_type: EntityType::Structure,
            score: 0.96,
        },
    ];

    let outcome = update_glossary("s1", &existing, &deleted, &detected);
    assert_eq!(
        outcome.added.len(),
        1,
        "only unseen non-deleted entity added"
    );
    assert_eq!(outcome.added[0].source, "桜丘高校");
    assert_eq!(outcome.added[0].target, None);
    assert!(outcome.added[0].is_pending_target());
    assert_eq!(outcome.entries.len(), 3);
    assert_eq!(outcome.entries[0].entity_type, EntityType::Character);
    assert_eq!(outcome.entries[1].target.as_deref(), Some("Misaki Custom"));

    let edited = apply_user_glossary_edit(
        Some(&outcome.added[0]),
        UserGlossaryEdit {
            series_id: "s1",
            source: "桜丘高校",
            aliases: vec!["桜丘".to_owned()],
            reading: Some("さくらがおか こうこう".to_owned()),
            target: None,
            entity_type: EntityType::Structure,
            lock_state: GlossaryLockState::Locked,
        },
    )
    .unwrap();
    assert_eq!(
        edited.target.as_deref(),
        Some("Sakuragaoka Koukou"),
        "reading auto-generates Hepburn target when target is empty"
    );
    assert!(edited.locked);
    assert!(edited.user_edited);
}

#[test]
fn select_page_glossary_prefers_longest_match_skips_null_target_and_matches_aliases() {
    let page = sample_dialogue(&[
        (1, "田中\n太郎と太郎が桜丘高校へ行く。"),
        (2, "黒崎も来るらしい。"),
    ]);
    let glossary = vec![
        GlossaryEntry {
            series_id: "s1".to_owned(),
            source: "田中太郎".to_owned(),
            aliases: vec!["太郎".to_owned()],
            reading: Some("たなか たろう".to_owned()),
            target: Some("Tanaka Tarou".to_owned()),
            entity_type: EntityType::Character,
            locked: true,
            user_edited: true,
        },
        GlossaryEntry {
            series_id: "s1".to_owned(),
            source: "桜丘高校".to_owned(),
            aliases: Vec::new(),
            reading: None,
            target: Some("Sakuragaoka High".to_owned()),
            entity_type: EntityType::Structure,
            locked: false,
            user_edited: true,
        },
        GlossaryEntry {
            series_id: "s1".to_owned(),
            source: "黒崎".to_owned(),
            aliases: Vec::new(),
            reading: None,
            target: None,
            entity_type: EntityType::Character,
            locked: false,
            user_edited: false,
        },
    ];

    let selected = select_page_glossary(&page, &glossary);
    assert!(
        selected.iter().all(|s| s.source != "黒崎"),
        "null target entries must be skipped"
    );
    assert_eq!(selected.len(), 3);
    assert_eq!(selected[0].matched_surface.chars().count(), 4);
    assert_eq!(selected[1].matched_surface.chars().count(), 4);
    assert_eq!(selected[2].matched_surface, "太郎");
    assert!(selected.iter().any(|s| s.matched_surface == "田中太郎"));
    assert!(selected.iter().any(|s| s.matched_surface == "桜丘高校"));

    let (prepared, replacements) = apply_page_glossary_placeholders(&page.items, &selected);
    assert!(prepared[0].t.contains("RTG0X"));
    assert!(prepared[0].t.contains("RTG1X"));
    assert!(!prepared[0].t.contains("田中"));
    let restored = restore_page_glossary_placeholders("rtg0x and RTG 1 X arrived", &replacements);
    assert!(restored.contains("Tanaka Tarou"));
    assert!(restored.contains("Sakuragaoka High"));

    let terms = page_glossary_to_terms(&selected);
    let payload = build_compact_llm_payload_with_hint(
        &CompactPromptInput {
            src_lang: "ja",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &terms,
            prev_lines: &[],
            items: &page.items,
        },
        None,
    );
    let parsed_payload: serde_json::Value = serde_json::from_str(&payload).unwrap();
    let ctx = parsed_payload["ctx"].as_str().unwrap();
    assert!(ctx.contains("田中太郎=Tanaka Tarou"));
    assert!(ctx.contains("桜丘高校=Sakuragaoka High"));
    assert!(!ctx.contains("黒崎"));
}

#[test]
fn verify_translation_detects_missing_names_builds_retry_hint_and_attaches_warnings() {
    let page = sample_dialogue(&[(1, "田中太郎が桜丘高校へ行く。")]);
    let glossary = vec![
        GlossaryEntry {
            series_id: "s1".to_owned(),
            source: "田中太郎".to_owned(),
            aliases: Vec::new(),
            reading: None,
            target: Some("Tanaka Tarou".to_owned()),
            entity_type: EntityType::Character,
            locked: true,
            user_edited: true,
        },
        GlossaryEntry {
            series_id: "s1".to_owned(),
            source: "桜丘高校".to_owned(),
            aliases: Vec::new(),
            reading: None,
            target: Some("Sakuragaoka High".to_owned()),
            entity_type: EntityType::Structure,
            locked: false,
            user_edited: true,
        },
    ];
    let selected = select_page_glossary(&page, &glossary);
    let bad_translation = TranslatedDialogueJson {
        d: vec![TranslatedDialogueLine {
            id: 1,
            t: "Tarou is going to the high school.".to_owned(),
        }],
    };
    let report = verify_translation(&bad_translation, &selected);
    assert!(!report.is_ok());
    assert_eq!(report.missing.len(), 2);
    assert_eq!(report.missing_bubble_ids, vec![1]);

    let hint = build_missing_glossary_retry_hint(&report).unwrap();
    assert!(hint.contains("田中太郎=Tanaka Tarou"));
    assert!(hint.contains("桜丘高校=Sakuragaoka High"));

    let mut rendered = compile_page_render_json(
        &page,
        &bad_translation,
        &RenderCompileOptions {
            engine_label: "gemini:test".to_owned(),
            target_lang: "en".to_owned(),
            font_scale_percent: 100,
            partial: false,
            fallback_used: false,
        },
    );
    attach_glossary_warnings(&mut rendered, report.missing);
    assert_eq!(rendered.glossary_warnings.len(), 2);
    assert_eq!(rendered.layers[0].missing_glossary_terms.len(), 2);
}

#[test]
fn rule_baseline_extracts_honorific_names_and_known_glossary_with_exact_offsets() {
    let page = sample_dialogue(&[(1, "おい黒崎先輩！桜丘高校へ行くぞ！")]);
    let glossary = vec![GlossaryEntry {
        series_id: "s1".to_owned(),
        source: "桜丘高校".to_owned(),
        aliases: Vec::new(),
        reading: None,
        target: Some("Sakuragaoka High".to_owned()),
        entity_type: EntityType::Structure,
        locked: false,
        user_edited: true,
    }];
    let ner_input = dialogue_to_ner_input(&page);
    let out = find_entities_rule_baseline(&ner_input, &glossary);
    assert_eq!(out.entities.len(), 2);
    for ent in &out.entities {
        let sliced = slice_code_points(&page.items[0].raw, ent.start, ent.end).unwrap();
        assert_eq!(sliced, ent.source);
    }
    assert!(out.entities.iter().any(|e| e.source == "黒崎"));
    assert!(out.entities.iter().any(|e| e.source == "桜丘高校"));
}

#[test]
fn unigram_tokenizer_handles_hiragana_split_newline_byte_fallback_and_offsets() {
    let mini_json = r#"{
        "truncation": { "max_length": 32 },
        "pre_tokenizer": {
            "type": "Sequence",
            "pretokenizers": [
                { "type": "Split", "pattern": { "Regex": "[ぁ-ん]" }, "behavior": "Isolated" },
                { "type": "Metaspace", "replacement": "▁", "prepend_scheme": "never" }
            ]
        },
        "model": {
            "type": "Unigram",
            "unk_id": 0,
            "byte_fallback": true,
            "vocab": [
                ["<unk>", 0.0],
                ["<s>", 0.0],
                ["</s>", 0.0],
                ["<pad>", 0.0],
                ["<0x0A>", 0.0],
                ["お", -4.0],
                ["い", -4.0],
                ["田中", -3.0],
                ["太郎", -3.0],
                ["さ", -4.0],
                ["ん", -4.0]
            ]
        }
    }"#;
    let tok = UnigramTokenizer::from_json_str(mini_json).unwrap();
    let text = "おい田中\n太郎さん";
    let enc = tok.encode(text);
    assert_eq!(enc.input_ids, vec![1, 5, 6, 7, 4, 8, 9, 10, 2]);
    assert_eq!(
        enc.offsets,
        vec![
            (0, 0),
            (0, 1),
            (1, 2),
            (2, 4),
            (4, 5),
            (5, 7),
            (7, 8),
            (8, 9),
            (0, 0)
        ]
    );
    for &(s, e) in &enc.offsets {
        if s < e {
            assert!(slice_code_points(text, s, e).is_some());
        }
    }
}

#[test]
fn unigram_tokenizer_loads_real_30m_artifact_when_present() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tok_path = root.join("training/artifacts/onnx_30m_manga/tokenizer.json");
    if !tok_path.is_file() {
        return;
    }
    let tok = UnigramTokenizer::from_file(&tok_path).unwrap();
    let text = "田中\n太郎隊長からの通信が途絶えました！";
    let enc = tok.encode(text);
    assert_eq!(enc.input_ids.first(), Some(&1));
    assert_eq!(enc.input_ids.last(), Some(&2));
    assert_eq!(enc.input_ids.len(), enc.offsets.len());
    for &(s, e) in &enc.offsets {
        if s < e {
            let sub = slice_code_points(text, s, e).unwrap();
            assert_ne!(sub, "");
        }
    }

    let parity_path = root.join("training/cache/hf_tokenizer_parity_200.json");
    if parity_path.is_file() {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(&parity_path).unwrap()).unwrap();
        assert_eq!(rows.len(), 200);
        for row in rows {
            let sample = row["text"].as_str().unwrap();
            let expected_ids: Vec<i64> = row["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_i64().unwrap())
                .collect();
            let expected_offsets: Vec<(usize, usize)> = row["offsets"]
                .as_array()
                .unwrap()
                .iter()
                .map(|pair| {
                    let arr = pair.as_array().unwrap();
                    (
                        usize::try_from(arr[0].as_u64().unwrap()).unwrap(),
                        usize::try_from(arr[1].as_u64().unwrap()).unwrap(),
                    )
                })
                .collect();
            let rust_enc = tok.encode(sample);
            assert_eq!(rust_enc.input_ids, expected_ids, "id mismatch for {sample}");
            assert_eq!(
                rust_enc.offsets, expected_offsets,
                "offset mismatch for {sample}"
            );
        }
    }
}
