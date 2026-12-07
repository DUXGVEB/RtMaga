// Copyright (c) 2025-2026 RtMaga (DUXGVEB). Source-available, not Open Source.
// See LICENSE and COPYRIGHT.md in the repository root for permitted uses and restrictions.

//! L5: Sandboxed light JavaScript deobfuscation (`boa_engine`) and Dean Edwards packer unpacker.

use std::sync::LazyLock;
use std::time::Duration;

use base64::Engine as _;
use boa_engine::{Context, JsArgs, JsNativeError, JsValue, NativeFunction, Source, js_string};
use regex::Regex;
use scraper::{Html, Selector};
use url::Url;

use crate::model::PageImage;
use crate::resolver::{CandidateOrigin, RawImageCandidate, resolve_page_images};

const MAX_SNIPPET_BYTES: usize = 256 * 1024;
const L5_JS_TIMEOUT: Duration = Duration::from_secs(5);
const L5_LOOP_LIMIT: u64 = 250_000;
const L5_RECURSION_LIMIT: usize = 64;
const L5_STACK_LIMIT: usize = 2048;

static SCRIPT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script").expect("valid script selector"));

static IMG_URL_EXTRACT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"https?://[^"'\s\\<>]+\.(?:jpe?g|png|webp|avif)(?:\?[^"'\s\\<>]*)?"#)
        .expect("valid image url regex")
});

/// Extracts targeted `<script>` blocks that appear to contain obfuscated/encoded image lists.
#[must_use]
pub fn extract_obfuscated_script_candidates(doc: &Html) -> Vec<String> {
    let mut out = Vec::new();
    for el in doc.select(&SCRIPT_SEL) {
        if el.value().attr("src").is_some() {
            continue;
        }
        let body = el.text().collect::<String>();
        if body.len() > MAX_SNIPPET_BYTES || body.trim().is_empty() {
            continue;
        }
        if body.contains("eval(function(p,a,c,k,e,")
            || body.contains("CryptoJS")
            || body.contains("atob(")
            || body.contains("String.fromCharCode")
            || body.contains("\\x68\\x74\\x74\\x70")
        {
            out.push(body);
        }
    }
    out
}

/// Runs L5 sandboxed JS deobfuscation on candidate scripts and returns screened [`PageImage`]s.
pub async fn probe_l5_light_js(html: &str, page_url: &Url, base: &Url) -> Vec<PageImage> {
    let snippets = {
        let doc = Html::parse_document(html);
        extract_obfuscated_script_candidates(&doc)
    };
    if snippets.is_empty() {
        return Vec::new();
    }

    let fut = tokio::task::spawn_blocking(move || {
        let mut collected = Vec::new();
        for snippet in snippets.into_iter().take(4) {
            if let Ok(text) = eval_snippet_sandboxed(&snippet) {
                collected.push(text);
            }
        }
        collected
    });

    let Ok(Ok(outputs)) = tokio::time::timeout(L5_JS_TIMEOUT, fut).await else {
        return Vec::new();
    };

    let mut candidates = Vec::new();
    for out in outputs {
        for m in IMG_URL_EXTRACT_RE.find_iter(&out) {
            candidates.push(RawImageCandidate {
                raw_url: m.as_str().to_owned(),
                fallbacks: Vec::new(),
                referer: page_url.clone(),
                origin: CandidateOrigin::ScriptEmbedded,
            });
        }
    }
    resolve_page_images(candidates, base).pages
}

/// Evaluates an isolated JS snippet inside `boa_engine` with zero network access and strict limits.
///
/// # Errors
///
/// Returns `Err` if JS execution exceeds limits or throws an uncaught error.
pub fn eval_snippet_sandboxed(snippet: &str) -> Result<String, String> {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut()
        .set_loop_iteration_limit(L5_LOOP_LIMIT);
    ctx.runtime_limits_mut()
        .set_recursion_limit(L5_RECURSION_LIMIT);
    ctx.runtime_limits_mut()
        .set_stack_size_limit(L5_STACK_LIMIT);

    let atob_fn = NativeFunction::from_fn_ptr(|_this, args, ctx| {
        let input = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(input.trim())
            .map_err(|e| JsNativeError::error().with_message(format!("atob failed: {e}")))?;
        let text = String::from_utf8_lossy(&decoded).into_owned();
        Ok(JsValue::from(js_string!(text)))
    });

    let btoa_fn = NativeFunction::from_fn_ptr(|_this, args, ctx| {
        let input = args
            .get_or_undefined(0)
            .to_string(ctx)?
            .to_std_string_escaped();
        let encoded = base64::engine::general_purpose::STANDARD.encode(input.as_bytes());
        Ok(JsValue::from(js_string!(encoded)))
    });

    let _ = ctx.register_global_builtin_callable(js_string!("atob"), 1, atob_fn);
    let _ = ctx.register_global_builtin_callable(js_string!("btoa"), 1, btoa_fn);

    let prelude = r"
        var window = globalThis;
        var __rtmaga_written = [];
        var document = {
            write: function(s) { __rtmaga_written.push(String(s)); },
            writeln: function(s) { __rtmaga_written.push(String(s)); }
        };
    ";
    let _ = ctx.eval(Source::from_bytes(prelude));

    let res = ctx
        .eval(Source::from_bytes(snippet))
        .map_err(|e| format!("js eval error: {e}"))?;

    let mut out = res
        .to_string(&mut ctx)
        .map(|s| s.to_std_string_escaped())
        .unwrap_or_default();

    let epilogue = r#"
        (function() {
            var parts = [__rtmaga_written.join("\n")];
            var keys = ["images", "pages", "chapterImages", "chapter_images", "pageList", "imgList", "imageUrls"];
            for (var i = 0; i < keys.length; i++) {
                var v = globalThis[keys[i]];
                if (v !== undefined) {
                    try { parts.push(JSON.stringify(v)); } catch (_) {}
                }
            }
            return parts.join("\n");
        })();
    "#;
    if let Ok(extra) = ctx.eval(Source::from_bytes(epilogue))
        && let Ok(s) = extra.to_string(&mut ctx)
    {
        out.push('\n');
        out.push_str(&s.to_std_string_escaped());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_atob_and_window_array_in_sandbox() {
        let snippet = r#"
            var encoded = "aHR0cHM6Ly9jZG4uZXhhbXBsZS5jb20vMDAxLmpwZw==";
            var chapterImages = [atob(encoded), "https://cdn.example.com/002.jpg"];
        "#;
        let out = eval_snippet_sandboxed(snippet).expect("sandbox eval succeeds");
        assert!(out.contains("https://cdn.example.com/001.jpg"));
        assert!(out.contains("https://cdn.example.com/002.jpg"));
    }

    #[test]
    fn aborts_infinite_loop_via_runtime_limits() {
        let err = eval_snippet_sandboxed("while (true) {}");
        assert!(err.is_err());
    }
}
