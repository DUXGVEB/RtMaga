use mangacore::CancellationToken;
use mangacore::ai_translate::extractor::{
    ExtractOptions, apply_glossary_placeholders, deduplicate_slice_blocks, detect_script_and_lang,
    extract_dialogue_json, restore_glossary_placeholders,
};
use mangacore::ai_translate::json_repair::parse_and_repair_translated_json;
use mangacore::ai_translate::providers::{
    CloudTranslateRequest, LocalNmtPromptInput, LocalNmtPromptMode, build_local_nmt_prompts,
    compute_local_nmt_max_tokens, compute_local_nmt_max_tokens_for_items, fetch_provider_models,
    is_truncated_hybrid_refinement, looks_untranslated_line, parse_local_nmt_numbered_output,
    select_complex_indices_for_refine, translate_with_cloud_api, translate_with_google,
};
use mangacore::ai_translate::render_json::{RenderCompileOptions, compile_page_render_json};
use mangacore::ai_translate::{
    AiTranslateError, DialogueItem, GlossaryTerm, LOCAL_NMT_PACK_HYMT3_18B,
    LOCAL_NMT_PACK_MLKIT_FAST, LOCAL_NMT_PACK_QWEN3_06B, LOCAL_NMT_PACKS,
    MAX_ITEMS_PER_LOCAL_NMT_BATCH, OcrRawBlock, OcrRawJson, OcrRawLine, ReadingDirection, SfxMode,
    TextDirection, TranslatedDialogueJson, TranslatedDialogueLine, TranslationEngineKind,
    TranslationStyle, default_model_for_engine, normalize_local_nmt_pack_id,
    parse_local_nmt_pack_id, recommended_presets,
};
use mangacore::url_manga::build_http_client;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn sample_jp_ocr() -> OcrRawJson {
    OcrRawJson {
        v: 1,
        w: 1000,
        h: 1400,
        script: "japanese".to_owned(),
        blocks: vec![
            OcrRawBlock {
                bbox: [720.0, 120.0, 765.0, 380.0],
                bubble_bbox: None,
                angle: 0.0,
                lang: "ja".to_owned(),
                bg_hex: "#FFFFFF".to_owned(),
                fg_hex: "#111111".to_owned(),
                uniform: true,
                lines: vec![OcrRawLine {
                    text: "おい！".to_owned(),
                    bbox: [725.0, 125.0, 760.0, 360.0],
                    conf: 0.95,
                }],
            },
            OcrRawBlock {
                bbox: [670.0, 130.0, 712.0, 390.0],
                bubble_bbox: None,
                angle: 0.0,
                lang: "ja".to_owned(),
                bg_hex: "#FFFFFF".to_owned(),
                fg_hex: "#111111".to_owned(),
                uniform: true,
                lines: vec![OcrRawLine {
                    text: "待てよ！".to_owned(),
                    bbox: [675.0, 135.0, 708.0, 385.0],
                    conf: 0.92,
                }],
            },
            OcrRawBlock {
                bbox: [120.0, 140.0, 180.0, 360.0],
                bubble_bbox: None,
                angle: 0.0,
                lang: "ja".to_owned(),
                bg_hex: "#101010".to_owned(),
                fg_hex: "#FFFFFF".to_owned(),
                uniform: true,
                lines: vec![OcrRawLine {
                    text: "行くぞ！".to_owned(),
                    bbox: [125.0, 145.0, 175.0, 355.0],
                    conf: 0.90,
                }],
            },
            OcrRawBlock {
                bbox: [400.0, 600.0, 520.0, 660.0],
                bubble_bbox: None,
                angle: 28.0,
                lang: "ja".to_owned(),
                bg_hex: "#888888".to_owned(),
                fg_hex: "#000000".to_owned(),
                uniform: false,
                lines: vec![OcrRawLine {
                    text: "ドーン".to_owned(),
                    bbox: [400.0, 600.0, 520.0, 660.0],
                    conf: 0.88,
                }],
            },
            OcrRawBlock {
                bbox: [490.0, 1365.0, 515.0, 1390.0],
                bubble_bbox: None,
                angle: 0.0,
                lang: "en".to_owned(),
                bg_hex: "#FFFFFF".to_owned(),
                fg_hex: "#000000".to_owned(),
                uniform: true,
                lines: vec![OcrRawLine {
                    text: "12".to_owned(),
                    bbox: [490.0, 1365.0, 515.0, 1390.0],
                    conf: 0.99,
                }],
            },
        ],
    }
}

#[test]
fn extractor_clusters_jp_vertical_rtl_filters_page_num_and_handles_sfx() {
    let raw = sample_jp_ocr();
    let dialogue = extract_dialogue_json(&raw, "hash01", &ExtractOptions::default());
    assert_eq!(dialogue.src_lang, "ja", "must auto-detect japanese");
    assert_eq!(
        dialogue.direction,
        ReadingDirection::Rtl,
        "japanese standard page must default to RTL"
    );
    assert_eq!(
        dialogue.items.len(),
        2,
        "adjacent vertical columns merge into 1 bubble, page number & SFX skipped"
    );
    assert_eq!(
        dialogue.items[0].raw, "おい！待てよ！",
        "rightmost vertical bubble ordered RTL and columns joined RTL"
    );
    assert_eq!(
        dialogue.items[0].dir,
        TextDirection::Vertical,
        "merged JP columns remain Vertical"
    );
    assert_eq!(
        dialogue.items[1].raw, "行くぞ！",
        "left bubble ordered second in RTL"
    );

    let with_sfx = extract_dialogue_json(
        &raw,
        "hash01",
        &ExtractOptions {
            source_lang: "auto".to_owned(),
            reading_direction: ReadingDirection::Auto,
            sfx_mode: SfxMode::Translate,
        },
    );
    assert_eq!(
        with_sfx.items.len(),
        3,
        "SfxMode::Translate must include SFX block"
    );

    let dup = deduplicate_slice_blocks(vec![raw.blocks[0].clone(), raw.blocks[0].clone()]);
    assert_eq!(
        dup.len(),
        1,
        "overlapping webtoon slice duplicates with IoU >= 0.5 must deduplicate"
    );
}

#[test]
fn json_repair_handles_fences_trailing_commas_truncation_and_missing_ids() {
    let dialogue = extract_dialogue_json(&sample_jp_ocr(), "hash01", &ExtractOptions::default());
    let fenced =
        "```json\n{\"d\":[{\"id\":1,\"t\":\"Này! Đợi đã!\"},{\"id\":2,\"t\":\"Đi thôi!\"},]}\n```";
    let (ok, partial) =
        parse_and_repair_translated_json(fenced, &dialogue.items).expect("repair fenced json");
    assert!(!partial, "all IDs present must set partial=false");
    assert_eq!(ok.d[0].t, "Này! Đợi đã!", "id 1 text matches");
    assert_eq!(ok.d[1].t, "Đi thôi!", "id 2 text matches");

    let truncated = "{\"d\":[{\"id\":1,\"t\":\"Đợi đã!\"";
    let (repaired, is_partial) = parse_and_repair_translated_json(truncated, &dialogue.items)
        .expect("repair truncated json");
    assert!(is_partial, "missing id 2 must mark partial=true");
    assert_eq!(repaired.d[0].t, "Đợi đã!", "id 1 preserved");
    assert_eq!(
        repaired.d[1].t, "行くぞ！",
        "missing id 2 must safely fall back to original raw text"
    );
}

#[test]
fn render_json_adapts_vertical_bubbles_scales_fonts_and_enforces_wcag_contrast() {
    let dialogue = extract_dialogue_json(&sample_jp_ocr(), "hash01", &ExtractOptions::default());
    let translated = TranslatedDialogueJson {
        d: vec![
            TranslatedDialogueLine {
                id: 1,
                t: "Này! Đợi tôi với nhé!".to_owned(),
            },
            TranslatedDialogueLine {
                id: 2,
                t: "Lên đường thôi!".to_owned(),
            },
        ],
    };
    let rendered = compile_page_render_json(
        &dialogue,
        &translated,
        &RenderCompileOptions {
            engine_label: "google_translate".to_owned(),
            target_lang: "vi".to_owned(),
            font_scale_percent: 100,
            partial: false,
            fallback_used: false,
        },
    );
    assert_eq!(rendered.layers.len(), 2, "must emit 2 bubble layers");
    assert_eq!(
        rendered.layers[0].color, "#111111",
        "light white bubble must use dark text"
    );
    assert_eq!(
        rendered.layers[1].color, "#F8F8F8",
        "dark black bubble must use light text"
    );
    assert!(
        rendered.layers[0].text_box.w > dialogue.items[0].bbox[2],
        "narrow vertical JP bubble must expand horizontally for Vietnamese text"
    );
    for layer in &rendered.layers {
        assert!(
            layer.font_px >= 11.0 && layer.font_px <= 42.0,
            "font size must stay bounded, got {}",
            layer.font_px
        );
        assert!(
            !layer.lines.is_empty(),
            "rendered bubble must have non-empty wrapped lines"
        );
        assert!(
            layer.mask.x >= 0.0 && layer.mask.x + layer.mask.w <= 1.001,
            "mask x+w must stay inside normalized page bounds"
        );
    }

    let glossary = vec![GlossaryTerm {
        term_src: "ルフィ".to_owned(),
        term_dst: "Luffy".to_owned(),
    }];
    let sample_items = vec![DialogueItem {
        id: 1,
        kind: mangacore::ai_translate::BubbleKind::Speech,
        dir: TextDirection::Horizontal,
        bbox: [0.1, 0.1, 0.2, 0.1],
        bubble_bbox: None,
        raw: "ルフィ行くぞ".to_owned(),
        bg: "#FFFFFF".to_owned(),
        fg: "#111111".to_owned(),
        uniform: true,
    }];
    let (prep, reps) = apply_glossary_placeholders(&sample_items, &glossary);
    assert!(
        prep[0].t.contains("RTG0X"),
        "glossary placeholder must replace source term"
    );
    assert_eq!(
        restore_glossary_placeholders("Đi thôi RTG0X!", &reps),
        "Đi thôi Luffy!",
        "placeholder restoration must inject exact glossary target"
    );
}

async fn spawn_mock_ai_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind local mock ai server");
    let addr = listener.local_addr().expect("read addr");
    let base = format!("http://{addr}");
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0_u8; 8192];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                let lower_req = req.to_ascii_lowercase();
                let (status, body) = if path.starts_with("/gtx_echo") {
                    if path.contains("%3C%3C%3C") {
                        (
                            "200 OK",
                            r#"[[["<<<1>>>\nおい！待てよ！\n<<<2>>>\nĐi thôi!","raw",null,null,10]],null,"ja"]"#
                                .to_owned(),
                        )
                    } else {
                        (
                            "200 OK",
                            r#"[[["Này! Đợi tôi với!","raw",null,null,10]],null,"ja"]"#.to_owned(),
                        )
                    }
                } else if path.starts_with("/gtx") {
                    (
                        "200 OK",
                        r#"[[["<<<1>>>\nNày! Đợi đã!\n<<<2>>>\nĐi thôi!","raw",null,null,10]],null,"ja"]"#
                            .to_owned(),
                    )
                } else if path.starts_with("/models/") && path.contains(":generateContent") {
                    if lower_req.contains("x-goog-api-key: valid-key") {
                        (
                            "200 OK",
                            r#"{"candidates":[{"content":{"parts":[{"text":"{\"d\":[{\"id\":1,\"t\":\"Này! Đợi đã!\"},{\"id\":2,\"t\":\"Đi thôi!\"}]}"}]}}]}"#
                                .to_owned(),
                        )
                    } else {
                        ("401 Unauthorized", r#"{"error":"bad key"}"#.to_owned())
                    }
                } else if path == "/openai/v1/chat/completions"
                    || path == "/api/v1/chat/completions"
                {
                    if lower_req.contains("authorization: bearer valid-key") {
                        (
                            "200 OK",
                            r#"{"choices":[{"message":{"content":"{\"d\":[{\"id\":1,\"t\":\"Này! Đợi đã!\"},{\"id\":2,\"t\":\"Đi thôi!\"}]}"}}]}"#
                                .to_owned(),
                        )
                    } else {
                        ("401 Unauthorized", r#"{"error":"unauthorized"}"#.to_owned())
                    }
                } else if path == "/v1/chat/completions" {
                    (
                        "200 OK",
                        r#"{"choices":[{"message":{"content":"{\"d\":[{\"id\":1,\"t\":\"Này! Đợi đã!\"},{\"id\":2,\"t\":\"Đi thôi!\"}]}"}}]}"#
                            .to_owned(),
                    )
                } else if path == "/openai/v1/models" {
                    (
                        "200 OK",
                        r#"{"data":[{"id":"llama-3.1-8b-instant"},{"id":"qwen/qwen3-32b"}]}"#
                            .to_owned(),
                    )
                } else {
                    ("404 Not Found", r#"{"error":"not found"}"#.to_owned())
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    (base, handle)
}

#[tokio::test]
async fn providers_translate_google_gemini_groq_and_fetch_models_against_mock() {
    let (base, handle) = spawn_mock_ai_server().await;
    let client = build_http_client().expect("build http client");
    let cancel = CancellationToken::new();
    let dialogue = extract_dialogue_json(&sample_jp_ocr(), "hash01", &ExtractOptions::default());

    let gtx_url = format!("{base}/gtx");
    let g_res = translate_with_google(
        &client,
        "ja",
        "vi",
        &dialogue.items,
        &[],
        Some(&gtx_url),
        &cancel,
    )
    .await
    .expect("google batch translate must succeed");
    assert_eq!(g_res.d.len(), 2, "google batch must return 2 lines");
    assert_eq!(g_res.d[0].t, "Này! Đợi đã!", "google line 1 matches");

    let gemini_res = translate_with_cloud_api(
        &client,
        &CloudTranslateRequest {
            engine: TranslationEngineKind::Gemini,
            api_key: "valid-key",
            model: "gemini-2.5-flash-lite",
            src_lang: "ja",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &[],
            prev_lines: &[],
            items: &dialogue.items,
            endpoint_override: Some(&base),
        },
        &cancel,
    )
    .await
    .expect("gemini translate must succeed");
    assert_eq!(gemini_res.0.d[1].t, "Đi thôi!", "gemini line 2 matches");

    let bad_key = translate_with_cloud_api(
        &client,
        &CloudTranslateRequest {
            engine: TranslationEngineKind::Groq,
            api_key: "bad",
            model: "llama-3.1-8b-instant",
            src_lang: "ja",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &[],
            prev_lines: &[],
            items: &dialogue.items,
            endpoint_override: Some(&base),
        },
        &cancel,
    )
    .await;
    assert!(
        matches!(bad_key, Err(AiTranslateError::InvalidApiKey(_))),
        "401 must map strictly to InvalidApiKey"
    );

    let models = fetch_provider_models(
        &client,
        TranslationEngineKind::Groq,
        "valid-key",
        Some(&base),
        &cancel,
    )
    .await
    .expect("groq model fetch must succeed");
    assert_eq!(models.len(), 2, "must parse both groq models");
    assert!(
        models
            .iter()
            .any(|m| m.id == "llama-3.1-8b-instant" && m.recommended),
        "recommended preset must be flagged"
    );

    handle.abort();
}

#[test]
fn detect_script_handles_all_caps_vietnamese_nfd_and_stray_cjk_noise() {
    let mk = |lang: &str, text: &str| OcrRawJson {
        v: 1,
        w: 800,
        h: 1200,
        script: "latin".to_owned(),
        blocks: vec![OcrRawBlock {
            bbox: [100.0, 100.0, 500.0, 260.0],
            bubble_bbox: None,
            angle: 0.0,
            lang: lang.to_owned(),
            bg_hex: "#FFFFFF".to_owned(),
            fg_hex: "#111111".to_owned(),
            uniform: true,
            lines: vec![OcrRawLine {
                text: text.to_owned(),
                bbox: [110.0, 110.0, 490.0, 240.0],
                conf: 0.94,
            }],
        }],
    };

    assert_eq!(
        detect_script_and_lang(&mk("und", "BẠN ĐỊNH LÀM GÌ THẾ NÀY?")),
        ("latin".to_owned(), "vi".to_owned()),
        "ALL-CAPS Vietnamese diacritics must detect as vi"
    );
    assert_eq!(
        detect_script_and_lang(&mk("und", "Không thể nào! Cậu thật sự làm vậy sao? 一二")),
        ("latin".to_owned(), "vi".to_owned()),
        "2 stray CJK noise chars inside Latin/Vietnamese dialogue must not hijack language to zh"
    );
    assert_eq!(
        detect_script_and_lang(&mk("und", "Tie\u{0302}\u{0301}ng Vie\u{0323}\u{0302}t")),
        ("latin".to_owned(), "vi".to_owned()),
        "NFD decomposed Vietnamese diacritics must normalize and detect as vi"
    );
    assert_eq!(
        detect_script_and_lang(&mk("vi", "Đi thôi nao")),
        ("latin".to_owned(), "vi".to_owned()),
        "ML Kit block lang vi vote + 1 Vietnamese char must detect as vi"
    );
    assert_eq!(
        detect_script_and_lang(&mk("en", "Hold on! Where are you going?")),
        ("latin".to_owned(), "en".to_owned()),
        "English dialogue must remain en"
    );
    assert_eq!(
        detect_script_and_lang(&mk("zh", "你在做什么？快停下来！")),
        ("chinese".to_owned(), "zh".to_owned()),
        "Chinese dialogue must detect as zh"
    );
}

#[test]
fn translation_engine_kind_serializes_and_accepts_openrouter_aliases() {
    let serialized =
        serde_json::to_string(&TranslationEngineKind::OpenRouter).expect("serialize OpenRouter");
    assert_eq!(serialized, "\"openrouter\"");
    assert_eq!(
        TranslationEngineKind::OpenRouter.as_storage_str(),
        "openrouter"
    );
    let from_ui: TranslationEngineKind =
        serde_json::from_str("\"openrouter\"").expect("deserialize openrouter");
    let from_legacy: TranslationEngineKind =
        serde_json::from_str("\"open_router\"").expect("deserialize open_router alias");
    assert_eq!(from_ui, TranslationEngineKind::OpenRouter);
    assert_eq!(from_legacy, TranslationEngineKind::OpenRouter);
    for variant in [
        TranslationEngineKind::GoogleTranslate,
        TranslationEngineKind::LocalNmt,
        TranslationEngineKind::LocalSlm,
        TranslationEngineKind::Gemini,
        TranslationEngineKind::Groq,
        TranslationEngineKind::OpenRouter,
    ] {
        let wire = serde_json::to_string(&variant).expect("serialize variant");
        let expected = format!("\"{}\"", variant.as_storage_str());
        assert_eq!(wire, expected);
        let back: TranslationEngineKind = serde_json::from_str(&wire).expect("round-trip variant");
        assert_eq!(back, variant);
    }
}

fn sample_90deg_and_bubble_ocr() -> OcrRawJson {
    OcrRawJson {
        v: 1,
        w: 720,
        h: 1024,
        script: "japanese".to_owned(),
        blocks: vec![
            OcrRawBlock {
                bbox: [540.0, 360.0, 580.0, 480.0],
                bubble_bbox: None,
                angle: 90.0,
                lang: "ja".to_owned(),
                bg_hex: "#8A8A8A".to_owned(),
                fg_hex: "#111111".to_owned(),
                uniform: false,
                lines: vec![OcrRawLine {
                    text: "俺森親太郎は".to_owned(),
                    bbox: [540.0, 360.0, 580.0, 480.0],
                    conf: 0.93,
                }],
            },
            OcrRawBlock {
                bbox: [140.0, 460.0, 170.0, 580.0],
                bubble_bbox: Some([90.0, 400.0, 250.0, 640.0]),
                angle: -90.0,
                lang: "ja".to_owned(),
                bg_hex: "#FFFFFF".to_owned(),
                fg_hex: "#111111".to_owned(),
                uniform: true,
                lines: vec![OcrRawLine {
                    text: "彼女を作る!!".to_owned(),
                    bbox: [140.0, 460.0, 170.0, 580.0],
                    conf: 0.95,
                }],
            },
        ],
    }
}

#[test]
fn vertical_90deg_non_uniform_dialogue_is_kept_and_bubble_bbox_expands_layout() {
    let raw = sample_90deg_and_bubble_ocr();
    let dialogue = extract_dialogue_json(&raw, "hash90", &ExtractOptions::default());
    assert_eq!(dialogue.items.len(), 2);
    assert!(dialogue.items.iter().any(|i| i.raw == "俺森親太郎は"));
    let bubble_item = dialogue
        .items
        .iter()
        .find(|i| i.raw == "彼女を作る!!")
        .expect("bubble item exists");
    assert!(bubble_item.bubble_bbox.is_some());

    let translated = TranslatedDialogueJson {
        d: dialogue
            .items
            .iter()
            .map(|i| TranslatedDialogueLine {
                id: i.id,
                t: if i.raw == "彼女を作る!!" {
                    "Kiếm bạn gái ngay!".to_owned()
                } else {
                    "Tôi là Mori Shintaro!".to_owned()
                },
            })
            .collect(),
    };
    let rendered = compile_page_render_json(
        &dialogue,
        &translated,
        &RenderCompileOptions {
            engine_label: "google_translate".to_owned(),
            target_lang: "vi".to_owned(),
            font_scale_percent: 100,
            partial: false,
            fallback_used: false,
        },
    );
    let expanded = rendered
        .layers
        .iter()
        .find(|l| l.original == "彼女を作る!!")
        .expect("expanded layer exists");
    assert!(expanded.mask.w >= 0.20 && expanded.font_px >= 20.0);
    let non_uniform = rendered
        .layers
        .iter()
        .find(|l| l.original == "俺森親太郎は")
        .expect("non-uniform layer exists");
    assert_eq!(non_uniform.mask.fill, "#F8F8F8");
}

#[tokio::test]
async fn local_slm_resolves_endpoint_variants_and_translates_without_api_key() {
    use mangacore::ai_translate::providers::resolve_local_slm_chat_url;

    assert_eq!(
        resolve_local_slm_chat_url("http://127.0.0.1:8080/v1/chat/completions"),
        "http://127.0.0.1:8080/v1/chat/completions"
    );
    assert_eq!(
        resolve_local_slm_chat_url("http://127.0.0.1:8080/v1/"),
        "http://127.0.0.1:8080/v1/chat/completions"
    );
    assert_eq!(
        resolve_local_slm_chat_url("http://127.0.0.1:8080"),
        "http://127.0.0.1:8080/v1/chat/completions"
    );

    let (base, handle) = spawn_mock_ai_server().await;
    let client = build_http_client().expect("build http client");
    let cancel = CancellationToken::new();
    let dialogue = extract_dialogue_json(&sample_jp_ocr(), "hashslm", &ExtractOptions::default());
    let full_ep = format!("{base}/v1/chat/completions");

    let (res, partial) = translate_with_cloud_api(
        &client,
        &CloudTranslateRequest {
            engine: TranslationEngineKind::LocalSlm,
            api_key: "",
            model: "local-slm",
            src_lang: "ja",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &[],
            prev_lines: &[],
            items: &dialogue.items,
            endpoint_override: Some(&full_ep),
        },
        &cancel,
    )
    .await
    .expect("local slm must hit /v1/chat/completions directly without 404 or api key error");
    assert!(!partial);
    assert_eq!(res.d.len(), 2);
    assert_eq!(res.d[0].t, "Này! Đợi đã!");
    handle.abort();
}

#[tokio::test]
async fn google_translate_retries_single_line_when_batch_echoes_source_japanese() {
    use mangacore::ai_translate::providers::looks_untranslated_line;

    assert!(looks_untranslated_line("フル無視", "フル無視", "ja", "vi"));
    assert!(looks_untranslated_line(
        "あんな目に遺うのが日常なの?",
        "あんな目に遺うのが日常なの?",
        "ja",
        "vi"
    ));
    assert!(!looks_untranslated_line(
        "フル無視",
        "Hoàn toàn bị bỏ qua",
        "ja",
        "vi"
    ));
    assert!(!looks_untranslated_line("...", "...", "ja", "vi"));

    let (base, handle) = spawn_mock_ai_server().await;
    let client = build_http_client().expect("build http client");
    let cancel = CancellationToken::new();
    let dialogue = extract_dialogue_json(&sample_jp_ocr(), "hashecho", &ExtractOptions::default());
    let echo_url = format!("{base}/gtx_echo");

    let res = translate_with_google(
        &client,
        "ja",
        "vi",
        &dialogue.items,
        &[],
        Some(&echo_url),
        &cancel,
    )
    .await
    .expect("google batch echo retry must succeed");
    assert_eq!(res.d.len(), 2, "google batch echo must return 2 lines");
    assert_eq!(res.d[0].t, "Này! Đợi tôi với!", "line 1 retried cleanly");
    assert_eq!(res.d[1].t, "Đi thôi!", "line 2 preserved");
    handle.abort();
}

async fn spawn_edge_ai_mock_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind edge mock server");
    let addr = listener.local_addr().expect("edge mock addr");
    let base = format!("http://{addr}");
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0_u8; 32768];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/");
                let body_part = req.split("\r\n\r\n").nth(1).unwrap_or("");
                let (status, body) = handle_edge_mock_route(method, path, body_part);
                if status == "DROP" {
                    return;
                }
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    (base, handle)
}

fn handle_edge_mock_route(method: &str, path: &str, body_part: &str) -> (&'static str, String) {
    if path.starts_with("/gtx_post") {
        if method == "POST" && body_part.starts_with("q=") {
            return (
                "200 OK",
                r#"[[["<<<1>>>\nDòng dài đã dịch","raw",null,null,10]],null,"ja"]"#.to_owned(),
            );
        }
        return ("414 URI Too Long", r#"{"error":"uri too long"}"#.to_owned());
    }
    if path.starts_with("/gtx_fallback") {
        if path.contains("client=gtx") {
            return ("DROP", String::new());
        }
        return (
            "200 OK",
            r#"[[["<<<1>>>\nFallback ok","raw",null,null,10]],null,"ja"]"#.to_owned(),
        );
    }
    if path.starts_with("/gtx_always_drop") {
        return ("DROP", String::new());
    }
    if path == "/api/v1/chat/completions" {
        if body_part.contains("\"test-403\"") {
            return (
                "403 Forbidden",
                r#"{"error":{"message":"Region blocked for this model"}}"#.to_owned(),
            );
        }
        if body_part.contains("\"test-402\"") {
            return (
                "402 Payment Required",
                r#"{"error":{"message":"Insufficient credits on account"}}"#.to_owned(),
            );
        }
        if body_part.contains("\"test-404\"") {
            return (
                "404 Not Found",
                r#"{"error":{"message":"Model retired on provider"}}"#.to_owned(),
            );
        }
        if body_part.contains("\"test-402-cap\"") {
            let max_tok = serde_json::from_str::<serde_json::Value>(body_part)
                .ok()
                .and_then(|v| v.get("max_tokens").and_then(serde_json::Value::as_u64))
                .unwrap_or(65536);
            if max_tok > 900 {
                return (
                    "402 Payment Required",
                    r#"{"error":{"message":"This request requires more credits, or fewer max_tokens. You requested up to 65536 tokens, but can only afford 900."}}"#.to_owned(),
                );
            }
            return (
                "200 OK",
                r#"{"choices":[{"message":{"content":"{\"d\":[{\"id\":1,\"t\":\"Đã tự giảm max_tokens\"}]}"}}]}"#
                    .to_owned(),
            );
        }
        if body_part.contains("\"test-400-rf\"") {
            if body_part.contains("response_format") {
                return (
                    "400 Bad Request",
                    r#"{"error":{"message":"response_format json_object is not supported"}}"#
                        .to_owned(),
                );
            }
            return (
                "200 OK",
                r#"{"choices":[{"message":{"content":"{\"d\":[{\"id\":1,\"t\":\"Đã dịch bỏ json_object\"}]}"}}]}"#
                    .to_owned(),
            );
        }
    }
    if path == "/api/v1/models" {
        let mut items = Vec::with_capacity(110);
        for i in 0..105 {
            items.push(format!(
                r#"{{"id":"alpha/model-{i:03}","name":"Alpha {i}"}}"#
            ));
        }
        items.push(r#"{"id":"qwen/qwen3-32b","name":"Qwen 3 32B"}"#.to_owned());
        items.push(r#"{"id":"openai/gpt-4.1-mini","name":"GPT 4.1 Mini"}"#.to_owned());
        items.push(r#"{"id":"openai/gpt-oss-20b:batch","name":"GPT OSS 20B Batch"}"#.to_owned());
        items.push(r#"{"id":"whisper-large-v3","name":"Whisper"}"#.to_owned());
        return ("200 OK", format!(r#"{{"data":[{}]}}"#, items.join(",")));
    }
    (
        "404 Not Found",
        r#"{"error":{"message":"not found"}}"#.to_owned(),
    )
}

#[tokio::test]
async fn google_translate_uses_post_for_long_text_falls_back_and_redacts_urls() {
    let (base, handle) = spawn_edge_ai_mock_server().await;
    let client = build_http_client().expect("build http client");
    let cancel = CancellationToken::new();
    let long_jp = "これは非常に長い漫画のセリフテストです。".repeat(25);
    let long_items = vec![DialogueItem {
        id: 1,
        kind: mangacore::ai_translate::BubbleKind::Speech,
        dir: TextDirection::Horizontal,
        bbox: [0.1, 0.1, 0.4, 0.2],
        bubble_bbox: None,
        raw: long_jp,
        bg: "#FFFFFF".to_owned(),
        fg: "#111111".to_owned(),
        uniform: true,
    }];
    let post_url = format!("{base}/gtx_post");
    let post_res = translate_with_google(
        &client,
        "ja",
        "vi",
        &long_items,
        &[],
        Some(&post_url),
        &cancel,
    )
    .await
    .expect("long google payload must use POST and succeed");
    assert_eq!(
        post_res.d[0].t, "Dòng dài đã dịch",
        "POST translation matches"
    );

    let short_items = vec![DialogueItem {
        id: 1,
        kind: mangacore::ai_translate::BubbleKind::Speech,
        dir: TextDirection::Horizontal,
        bbox: [0.1, 0.1, 0.3, 0.1],
        bubble_bbox: None,
        raw: "こんにちは".to_owned(),
        bg: "#FFFFFF".to_owned(),
        fg: "#111111".to_owned(),
        uniform: true,
    }];
    let fb_url = format!("{base}/gtx_fallback");
    let fb_res = translate_with_google(
        &client,
        "ja",
        "vi",
        &short_items,
        &[],
        Some(&fb_url),
        &cancel,
    )
    .await
    .expect("transport drop on first mode must fall back to next mode");
    assert_eq!(fb_res.d[0].t, "Fallback ok", "fallback mode succeeds");

    let drop_url = format!("{base}/gtx_always_drop");
    let err = translate_with_google(
        &client,
        "ja",
        "vi",
        &short_items,
        &[],
        Some(&drop_url),
        &cancel,
    )
    .await
    .expect_err("all dropped modes must return network error");
    let err_str = err.to_string();
    assert!(
        !err_str.contains("?client=") && !err_str.contains("q="),
        "network error must never leak raw query URL: {err_str}"
    );
    handle.abort();
}

#[tokio::test]
async fn cloud_provider_distinguishes_403_402_404_retries_400_and_updates_openrouter_presets() {
    let presets = mangacore::ai_translate::recommended_presets(TranslationEngineKind::OpenRouter);
    assert!(
        !presets.iter().any(|p| p.id == "qwen/qwen-2.5-7b-instruct"),
        "retired qwen-2.5-7b-instruct must be removed from OpenRouter presets"
    );
    assert!(
        presets.iter().any(|p| p.id == "qwen/qwen3-32b"),
        "active qwen/qwen3-32b must be present in OpenRouter presets"
    );

    let (base, handle) = spawn_edge_ai_mock_server().await;
    let client = build_http_client().expect("build http client");
    let cancel = CancellationToken::new();
    let items = vec![DialogueItem {
        id: 1,
        kind: mangacore::ai_translate::BubbleKind::Speech,
        dir: TextDirection::Horizontal,
        bbox: [0.1, 0.1, 0.3, 0.1],
        bubble_bbox: None,
        raw: "こんにちは".to_owned(),
        bg: "#FFFFFF".to_owned(),
        fg: "#111111".to_owned(),
        uniform: true,
    }];

    let mk_req = |model: &'static str| CloudTranslateRequest {
        engine: TranslationEngineKind::OpenRouter,
        api_key: "test-key",
        model,
        src_lang: "ja",
        dst_lang: "vi",
        style: TranslationStyle::Natural,
        keep_honorifics: true,
        glossary: &[],
        prev_lines: &[],
        items: &items,
        endpoint_override: Some(&base),
    };

    let err403 = translate_with_cloud_api(&client, &mk_req("test-403"), &cancel)
        .await
        .expect_err("403 must fail");
    assert!(
        matches!(err403, AiTranslateError::ProviderForbidden(ref m) if m.contains("Region blocked")),
        "403 must map to ProviderForbidden with extracted message, got {err403:?}"
    );

    let err402 = translate_with_cloud_api(&client, &mk_req("test-402"), &cancel)
        .await
        .expect_err("402 must fail");
    assert!(
        matches!(err402, AiTranslateError::InsufficientCredits(ref m) if m.contains("Insufficient credits")),
        "402 must map to InsufficientCredits with extracted message, got {err402:?}"
    );

    let err404 = translate_with_cloud_api(&client, &mk_req("test-404"), &cancel)
        .await
        .expect_err("404 must fail");
    let s404 = err404.to_string();
    assert!(
        s404.contains("Model retired on provider") && !s404.contains("{\"error\""),
        "404 error must extract clean message without raw JSON, got {s404}"
    );

    let (ok400, _) = translate_with_cloud_api(&client, &mk_req("test-400-rf"), &cancel)
        .await
        .expect("400 response_format error must retry cleanly without response_format");
    assert_eq!(
        ok400.d[0].t, "Đã dịch bỏ json_object",
        "retry output matches"
    );

    let (ok402cap, _) = translate_with_cloud_api(&client, &mk_req("test-402-cap"), &cancel)
        .await
        .expect("402 with affordable max_tokens must auto-cap and retry");
    assert_eq!(
        ok402cap.d[0].t, "Đã tự giảm max_tokens",
        "auto-capped OpenRouter request must succeed"
    );

    let live = fetch_provider_models(
        &client,
        TranslationEngineKind::OpenRouter,
        "test-key",
        Some(&base),
        &cancel,
    )
    .await
    .expect("fetch models must succeed");
    assert!(
        live.iter().any(|m| m.id == "openai/gpt-4.1-mini"),
        "live OpenRouter list must not truncate models after index 80"
    );
    assert!(
        !live.iter().any(|m| m.id.contains(":batch")),
        "batch-only OpenRouter models must be filtered out"
    );
    assert!(
        !live.iter().any(|m| m.id.contains("whisper")),
        "non-chat audio models must be filtered out"
    );
    handle.abort();
}

#[test]
fn deduplicate_slice_blocks_handles_clipped_containment_and_prefers_higher_quality() {
    let full_bubble = OcrRawBlock {
        bbox: [100.0, 1900.0, 320.0, 2060.0],
        bubble_bbox: None,
        angle: 0.0,
        lang: "en".to_owned(),
        bg_hex: "#FFFFFF".to_owned(),
        fg_hex: "#111111".to_owned(),
        uniform: true,
        lines: vec![
            OcrRawLine {
                text: "Hold on!".to_owned(),
                bbox: [110.0, 1910.0, 310.0, 1970.0],
                conf: 0.94,
            },
            OcrRawLine {
                text: "We are almost there.".to_owned(),
                bbox: [110.0, 1980.0, 310.0, 2050.0],
                conf: 0.92,
            },
        ],
    };
    let clipped_band_edge = OcrRawBlock {
        bbox: [105.0, 1975.0, 315.0, 2055.0],
        bubble_bbox: None,
        angle: 0.0,
        lang: "en".to_owned(),
        bg_hex: "#FFFFFF".to_owned(),
        fg_hex: "#111111".to_owned(),
        uniform: true,
        lines: vec![OcrRawLine {
            text: "We are almost".to_owned(),
            bbox: [110.0, 1980.0, 310.0, 2050.0],
            conf: 0.72,
        }],
    };
    let dedup = deduplicate_slice_blocks(vec![clipped_band_edge, full_bubble]);
    assert_eq!(
        dedup.len(),
        1,
        "clipped overlap with containment >= 0.70 must collapse into one block"
    );
    assert_eq!(
        dedup[0].lines.len(),
        2,
        "must retain full higher-quality block"
    );
}

#[test]
fn extractor_filters_vertical_furigana_and_groups_jittered_columns_and_rows() {
    let jp_with_ruby_and_jitter = OcrRawJson {
        v: 1,
        w: 1000,
        h: 1400,
        script: "japanese".to_owned(),
        blocks: vec![OcrRawBlock {
            bbox: [600.0, 120.0, 740.0, 420.0],
            bubble_bbox: None,
            angle: 0.0,
            lang: "ja".to_owned(),
            bg_hex: "#FFFFFF".to_owned(),
            fg_hex: "#111111".to_owned(),
            uniform: true,
            lines: vec![
                OcrRawLine {
                    text: "まて".to_owned(),
                    bbox: [718.0, 130.0, 732.0, 240.0],
                    conf: 0.85,
                },
                OcrRawLine {
                    text: "待て".to_owned(),
                    bbox: [678.0, 125.0, 714.0, 250.0],
                    conf: 0.95,
                },
                OcrRawLine {
                    text: "よ！".to_owned(),
                    bbox: [681.0, 260.0, 717.0, 380.0],
                    conf: 0.93,
                },
                OcrRawLine {
                    text: "行くぞ".to_owned(),
                    bbox: [620.0, 130.0, 656.0, 360.0],
                    conf: 0.94,
                },
            ],
        }],
    };
    let jp_out = extract_dialogue_json(
        &jp_with_ruby_and_jitter,
        "h_ruby",
        &ExtractOptions::default(),
    );
    assert_eq!(jp_out.items.len(), 1);
    assert_eq!(
        jp_out.items[0].raw, "待てよ！行くぞ",
        "furigana ruby column dropped and 3px X-jittered vertical column stays top-to-bottom"
    );

    let en_jitter = OcrRawJson {
        v: 1,
        w: 1000,
        h: 1400,
        script: "latin".to_owned(),
        blocks: vec![OcrRawBlock {
            bbox: [100.0, 200.0, 520.0, 290.0],
            bubble_bbox: None,
            angle: 0.0,
            lang: "en".to_owned(),
            bg_hex: "#FFFFFF".to_owned(),
            fg_hex: "#111111".to_owned(),
            uniform: true,
            lines: vec![
                OcrRawLine {
                    text: "world!".to_owned(),
                    bbox: [260.0, 200.0, 420.0, 232.0],
                    conf: 0.92,
                },
                OcrRawLine {
                    text: "Hello".to_owned(),
                    bbox: [110.0, 204.0, 240.0, 236.0],
                    conf: 0.95,
                },
                OcrRawLine {
                    text: "Next line".to_owned(),
                    bbox: [110.0, 252.0, 300.0, 284.0],
                    conf: 0.94,
                },
            ],
        }],
    };
    let en_out = extract_dialogue_json(&en_jitter, "h_en", &ExtractOptions::default());
    assert_eq!(en_out.items.len(), 1);
    assert_eq!(
        en_out.items[0].raw, "Hello world! Next line",
        "4px Y-jittered horizontal row stays left-to-right"
    );
}

#[test]
fn extractor_detects_short_ru_and_th_dialogue() {
    let ru_raw = OcrRawJson {
        v: 1,
        w: 1400,
        h: 2000,
        script: "cyrillic".to_owned(),
        blocks: vec![OcrRawBlock {
            bbox: [120.0, 200.0, 210.0, 224.0],
            bubble_bbox: None,
            angle: 0.0,
            lang: "ru".to_owned(),
            bg_hex: "#FFFFFF".to_owned(),
            fg_hex: "#111111".to_owned(),
            uniform: true,
            lines: vec![OcrRawLine {
                text: "Да!".to_owned(),
                bbox: [120.0, 200.0, 210.0, 224.0],
                conf: 0.88,
            }],
        }],
    };
    let (ru_script, ru_lang) = detect_script_and_lang(&ru_raw);
    assert_eq!(ru_script, "cyrillic");
    assert_eq!(ru_lang, "ru");
    let ru_out = extract_dialogue_json(&ru_raw, "h_ru", &ExtractOptions::default());
    assert_eq!(ru_out.items.len(), 1);
    assert_eq!(ru_out.items[0].raw, "Да!");

    let th_raw = OcrRawJson {
        v: 1,
        w: 1400,
        h: 2000,
        script: "thai".to_owned(),
        blocks: vec![OcrRawBlock {
            bbox: [120.0, 200.0, 260.0, 224.0],
            bubble_bbox: None,
            angle: 0.0,
            lang: "th".to_owned(),
            bg_hex: "#FFFFFF".to_owned(),
            fg_hex: "#111111".to_owned(),
            uniform: true,
            lines: vec![OcrRawLine {
                text: "ใช่!".to_owned(),
                bbox: [120.0, 200.0, 260.0, 224.0],
                conf: 0.90,
            }],
        }],
    };
    let (th_script, th_lang) = detect_script_and_lang(&th_raw);
    assert_eq!(th_script, "thai");
    assert_eq!(th_lang, "th");
    let th_out = extract_dialogue_json(&th_raw, "h_th", &ExtractOptions::default());
    assert_eq!(th_out.items.len(), 1);
    assert_eq!(th_out.items[0].raw, "ใช่!");
}

#[test]
fn extractor_preserves_tiny_uniform_bubbles_and_drops_stray_dot() {
    let tiny_bubbles = OcrRawJson {
        v: 1,
        w: 1400,
        h: 2000,
        script: "japanese".to_owned(),
        blocks: vec![
            OcrRawBlock {
                bbox: [900.0, 120.0, 916.0, 190.0],
                bubble_bbox: None,
                angle: 0.0,
                lang: "ja".to_owned(),
                bg_hex: "#FFFFFF".to_owned(),
                fg_hex: "#111111".to_owned(),
                uniform: true,
                lines: vec![OcrRawLine {
                    text: "え".to_owned(),
                    bbox: [900.0, 120.0, 916.0, 190.0],
                    conf: 0.30,
                }],
            },
            OcrRawBlock {
                bbox: [120.0, 400.0, 160.0, 428.0],
                bubble_bbox: None,
                angle: 0.0,
                lang: "und".to_owned(),
                bg_hex: "#FFFFFF".to_owned(),
                fg_hex: "#111111".to_owned(),
                uniform: true,
                lines: vec![OcrRawLine {
                    text: "!?".to_owned(),
                    bbox: [120.0, 400.0, 160.0, 428.0],
                    conf: 0.65,
                }],
            },
            OcrRawBlock {
                bbox: [400.0, 500.0, 408.0, 508.0],
                bubble_bbox: None,
                angle: 0.0,
                lang: "und".to_owned(),
                bg_hex: "#888888".to_owned(),
                fg_hex: "#111111".to_owned(),
                uniform: false,
                lines: vec![OcrRawLine {
                    text: ".".to_owned(),
                    bbox: [400.0, 500.0, 408.0, 508.0],
                    conf: 0.25,
                }],
            },
        ],
    };
    let out = extract_dialogue_json(&tiny_bubbles, "h_tiny", &ExtractOptions::default());
    assert_eq!(out.v, mangacore::ai_translate::AI_PIPELINE_SCHEMA_VERSION);
    assert_eq!(
        out.items.len(),
        2,
        "must preserve tiny uniform kana & exclamation bubble while dropping stray dot"
    );
    assert_eq!(out.items[0].raw, "え");
    assert_eq!(out.items[1].raw, "!?");
}

#[test]
fn local_nmt_pack_ids_and_token_caps_support_three_speed_tiers() {
    assert_eq!(
        default_model_for_engine(TranslationEngineKind::LocalNmt),
        LOCAL_NMT_PACK_MLKIT_FAST
    );
    assert_eq!(
        LOCAL_NMT_PACKS,
        &[
            LOCAL_NMT_PACK_MLKIT_FAST,
            LOCAL_NMT_PACK_QWEN3_06B,
            LOCAL_NMT_PACK_HYMT3_18B
        ]
    );
    assert_eq!(MAX_ITEMS_PER_LOCAL_NMT_BATCH, 24);

    let presets = recommended_presets(TranslationEngineKind::LocalNmt);
    assert_eq!(presets.len(), 3);
    assert_eq!(presets[0].id, LOCAL_NMT_PACK_MLKIT_FAST);
    assert_eq!(presets[1].id, LOCAL_NMT_PACK_QWEN3_06B);
    assert_eq!(presets[2].id, LOCAL_NMT_PACK_HYMT3_18B);

    assert_eq!(
        parse_local_nmt_pack_id("mlkit_fast"),
        Some(LOCAL_NMT_PACK_MLKIT_FAST)
    );
    assert_eq!(
        parse_local_nmt_pack_id("qwen3_06b"),
        Some(LOCAL_NMT_PACK_QWEN3_06B)
    );
    assert_eq!(
        parse_local_nmt_pack_id("qwen35_08b"),
        Some(LOCAL_NMT_PACK_QWEN3_06B)
    );
    assert_eq!(
        parse_local_nmt_pack_id("hymt3_18b"),
        Some(LOCAL_NMT_PACK_HYMT3_18B)
    );
    assert_eq!(
        parse_local_nmt_pack_id("qwen35_2b"),
        Some(LOCAL_NMT_PACK_HYMT3_18B)
    );
    assert_eq!(parse_local_nmt_pack_id("unknown"), None);
    assert_eq!(
        normalize_local_nmt_pack_id("invalid"),
        LOCAL_NMT_PACK_MLKIT_FAST
    );
    assert_eq!(compute_local_nmt_max_tokens(0), 96);
    assert_eq!(compute_local_nmt_max_tokens(1), 96);
    assert_eq!(compute_local_nmt_max_tokens(16), 352);
    assert_eq!(compute_local_nmt_max_tokens(64), 448);
}

#[test]
fn local_nmt_numbered_protocol_maps_merged_ids_and_detects_en_echo() {
    let merged_items = vec![
        DialogueItem {
            id: 1,
            kind: mangacore::ai_translate::BubbleKind::Speech,
            dir: TextDirection::Horizontal,
            bbox: [0.1, 0.1, 0.3, 0.1],
            bubble_bbox: None,
            raw: "What are you doing here?".to_owned(),
            bg: "#FFFFFF".to_owned(),
            fg: "#111111".to_owned(),
            uniform: true,
        },
        DialogueItem {
            id: 1001,
            kind: mangacore::ai_translate::BubbleKind::Speech,
            dir: TextDirection::Horizontal,
            bbox: [0.1, 0.3, 0.3, 0.1],
            bubble_bbox: None,
            raw: "Hold on, wait for me!".to_owned(),
            bg: "#FFFFFF".to_owned(),
            fg: "#111111".to_owned(),
            uniform: true,
        },
    ];
    let (sys_qwen, user_qwen) = build_local_nmt_prompts(
        &LocalNmtPromptInput {
            pack_id: LOCAL_NMT_PACK_QWEN3_06B,
            src_lang: "en",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &[],
            items: &merged_items,
        },
        LocalNmtPromptMode::Standard,
    );
    assert!(sys_qwen.contains("English") && sys_qwen.contains("Vietnamese"));
    assert!(user_qwen.contains("1|What are you doing here?"));
    assert!(user_qwen.contains("2|Hold on, wait for me!"));
    assert!(!user_qwen.contains("1001"));

    let (sys_hy, user_hy) = build_local_nmt_prompts(
        &LocalNmtPromptInput {
            pack_id: LOCAL_NMT_PACK_HYMT3_18B,
            src_lang: "en",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &[],
            items: &merged_items,
        },
        LocalNmtPromptMode::Standard,
    );
    assert_eq!(sys_hy, "");
    assert!(user_hy.contains("Vietnamese"));
    assert!(user_qwen.ends_with("/no_think"));
    assert!(compute_local_nmt_max_tokens_for_items(&merged_items, 144) <= 144);
    assert_eq!(
        select_complex_indices_for_refine(&merged_items, 1, 200),
        vec![0]
    );
    let (pos_parsed, pos_partial) = parse_local_nmt_numbered_output(
        "1|Cậu đang làm gì ở đây thế?\nKhoan đã, đợi tôi với!",
        &merged_items,
    )
    .expect("positional fallback fills unnumbered second line");
    assert!(!pos_partial);
    assert_eq!(pos_parsed.d[1].t, "Khoan đã, đợi tôi với!");

    let (parsed, partial) = parse_local_nmt_numbered_output(
        "<think>draft</think>\n1|Cậu đang làm gì ở đây thế?\n2|Khoan đã, đợi tôi với!",
        &merged_items,
    )
    .expect("numbered parse must map sequential indices back to merged ids");
    assert!(!partial);
    assert_eq!(parsed.d[0].id, 1);
    assert_eq!(parsed.d[0].t, "Cậu đang làm gì ở đây thế?");
    assert_eq!(parsed.d[1].id, 1001);
    assert_eq!(parsed.d[1].t, "Khoan đã, đợi tôi với!");

    assert!(looks_untranslated_line(
        "What are you doing here?",
        "What are you doing right now?",
        "en",
        "vi"
    ));
    assert!(!looks_untranslated_line(
        "What are you doing here?",
        "Cậu đang làm gì ở đây thế?",
        "en",
        "vi"
    ));
}

#[test]
fn json_repair_strips_qwen_thinking_blocks_before_extracting_payload() {
    let dialogue = extract_dialogue_json(&sample_jp_ocr(), "h_think", &ExtractOptions::default());
    let with_think = format!(
        "<think>Draft: {{\"bad\": 1}} checking honorifics</think>\n```json\n{{\"d\":[{{\"id\":{},\"t\":\"Đợi đã!\"}},{{\"id\":{},\"t\":\"Cậu định làm gì thế?!\"}}]}}\n```",
        dialogue.items[0].id, dialogue.items[1].id
    );
    let (parsed, partial) =
        parse_and_repair_translated_json(&with_think, &dialogue.items).expect("strip think json");
    assert!(!partial);
    assert_eq!(parsed.d.len(), 2);
    assert_eq!(parsed.d[0].t, "Đợi đã!");
    assert_eq!(parsed.d[1].t, "Cậu định làm gì thế?!");

    let unclosed_think = "<think>unfinished thought without closing tag";
    assert!(parse_and_repair_translated_json(unclosed_think, &dialogue.items).is_err());
}

#[test]
fn local_nmt_prompts_avoid_literal_n_pipe_and_budget_cjk_tokens() {
    let jp_items: Vec<DialogueItem> = [
        "そんな無茶な計画は絶対に失敗するぞ。",
        "本当に大丈夫なのか？敵の数は予想以上だ。",
        "北の門はすでに封鎖されているらしい。",
        "気をつけろ、あそこには古い罠が残っている。",
        "誰が止めても、必ず真実を突き止めてみせる！",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, raw)| DialogueItem {
        id: u16::try_from(i + 1).expect("small id"),
        kind: mangacore::ai_translate::BubbleKind::Speech,
        dir: TextDirection::Horizontal,
        bbox: [0.1, 0.1, 0.3, 0.1],
        bubble_bbox: None,
        raw: raw.to_owned(),
        bg: "#FFFFFF".to_owned(),
        fg: "#111111".to_owned(),
        uniform: true,
    })
    .collect();

    let (sys_qwen, user_qwen) = build_local_nmt_prompts(
        &LocalNmtPromptInput {
            pack_id: LOCAL_NMT_PACK_QWEN3_06B,
            src_lang: "ja",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &[],
            items: &jp_items,
        },
        LocalNmtPromptMode::Standard,
    );
    assert!(!sys_qwen.contains("N|"));
    assert!(!user_qwen.contains("N|"));

    let (sys_hy, user_hy) = build_local_nmt_prompts(
        &LocalNmtPromptInput {
            pack_id: LOCAL_NMT_PACK_HYMT3_18B,
            src_lang: "ja",
            dst_lang: "vi",
            style: TranslationStyle::Natural,
            keep_honorifics: true,
            glossary: &[],
            items: &jp_items,
        },
        LocalNmtPromptMode::StrictRetry,
    );
    assert_eq!(sys_hy, "");
    assert!(!user_hy.contains("N|"));
    assert!(!user_hy.contains("IMPORTANT:"));

    let budget = compute_local_nmt_max_tokens_for_items(&jp_items, 224);
    assert!((180..=224).contains(&budget));
}

#[test]
fn local_nmt_parser_handles_gt_separator_and_sanitizes_n_pipe_leaks() {
    let items: Vec<DialogueItem> = [
        "おい、待ってくれ！",
        "そんな無茶な計画は絶対に失敗するぞ。",
        "心配するな、もう準備は終わっている。",
        "誰が止めても、必ず真実を突き止めてみせる！",
        "気をつけろ、あそこには古い罠が残っている。",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, raw)| DialogueItem {
        id: u16::try_from(i + 1).expect("small id"),
        kind: mangacore::ai_translate::BubbleKind::Speech,
        dir: TextDirection::Horizontal,
        bbox: [0.1, 0.1, 0.3, 0.1],
        bubble_bbox: None,
        raw: raw.to_owned(),
        bg: "#FFFFFF".to_owned(),
        fg: "#111111".to_owned(),
        uniform: true,
    })
    .collect();

    let (parsed_gt, partial_gt) = parse_local_nmt_numbered_output(
        "1|Này, đợi đã!\n2|Kế hoạch đó sẽ thất bại.\n3>Đừng lo, xong rồi.\n4>Dù ai ngăn cản cũng sẽ tìm ra sự thật!\n5>Cẩn thận, ở đó có bẫy cũ.",
        &items,
    )
    .expect("must parse > separator cleanly");
    assert!(!partial_gt);
    assert_eq!(parsed_gt.d[2].t, "Đừng lo, xong rồi.");
    assert_eq!(parsed_gt.d[3].t, "Dù ai ngăn cản cũng sẽ tìm ra sự thật!");
    assert_eq!(parsed_gt.d[4].t, "Cẩn thận, ở đó có bẫy cũ.");

    let (parsed_n, partial_n) = parse_local_nmt_numbered_output(
        "N|Này, đợi đã!\nN|N|\nN|Đừng lo, xong rồi.N|\n4|N|Tìm ra sự thật!\n5|N|N|S|N|...",
        &items,
    )
    .expect("must strip N| leaks and reject pure N|N| noise");
    assert!(partial_n);
    assert_eq!(parsed_n.d[0].t, "Này, đợi đã!");
    assert_eq!(parsed_n.d[1].t, items[1].raw);
    assert_eq!(parsed_n.d[2].t, "Đừng lo, xong rồi.");
    assert_eq!(parsed_n.d[3].t, "Tìm ra sự thật!");
    assert_eq!(parsed_n.d[4].t, items[4].raw);

    assert!(is_truncated_hybrid_refinement(
        "気をつけろ、あそこには古い罠が残っている。",
        "Hãy cẩn thận, đằng kia có cái bẫy cũ.",
        "Hã"
    ));
    assert!(!is_truncated_hybrid_refinement(
        "気をつけろ、あそこには古い罠が残っている。",
        "Hãy cẩn thận, đằng kia có cái bẫy cũ.",
        "Cẩn thận, chỗ đó có bẫy cũ."
    ));
}
