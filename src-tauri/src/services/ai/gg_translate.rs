//! Free Google Translate (`translate_a/single`) batch translator with pooled HTTP clients,
//! proxy domain-rule support, POST payload transport, exponential backoff, instant cancellation,
//! and post-translation glossary substitution.

use std::sync::LazyLock;
use std::time::Duration;

use dashmap::DashMap;
use mangacore::{ProxyConfig, ProxyEndpoint};
use regex::Regex;
use reqwest::Client;
use tokio::sync::watch;

use crate::error::AppError;
use crate::services::ai::clustering::ClusteredBubble;
use crate::services::ai::protocol::{GlossaryTerm, apply_glossary_substitution};

/// Delimiter used to batch multiple speech bubbles into a single HTTP request.
pub(crate) const GG_BATCH_DELIMITER: &str = "\n|||\n";

const GG_ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
const MAX_ATTEMPTS: u32 = 3;
const BASE_BACKOFF_MS: u64 = 400;
const MAX_PROXY_CLIENTS: usize = 8;

static DIRECT_GG_CLIENT: LazyLock<Result<Client, String>> = LazyLock::new(|| {
    Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0")
        .build()
        .map_err(|e| format!("failed to build direct google translate HTTP client: {e}"))
});

static PROXY_GG_CLIENTS: LazyLock<DashMap<String, Client>> = LazyLock::new(DashMap::new);

static DELIM_SPLIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s*[|｜](?:\s*[|｜]){1,2}\s*").expect("gg delimiter regex is valid")
});

/// Translates a slice of [`ClusteredBubble`]s in a single batched Google Translate request.
///
/// Returns `Ok(None)` immediately if `cancel_rx` changes away from `expected_gen`.
///
/// # Errors
///
/// Returns [`AppError::Network`] if the HTTP client cannot be built or all retry attempts fail.
pub(crate) async fn translate_bubbles_gg(
    proxy: Option<&ProxyConfig>,
    bubbles: &[ClusteredBubble],
    target_lang: &str,
    glossary: &[GlossaryTerm],
    mut cancel_rx: watch::Receiver<u64>,
    expected_gen: u64,
) -> Result<Option<Vec<String>>, AppError> {
    if *cancel_rx.borrow() != expected_gen {
        return Ok(None);
    }
    if bubbles.is_empty() {
        return Ok(Some(Vec::new()));
    }

    let joined = bubbles
        .iter()
        .map(|b| b.source_text.trim())
        .collect::<Vec<_>>()
        .join(GG_BATCH_DELIMITER);

    let mut url = url::Url::parse(GG_ENDPOINT).map_err(|e| AppError::Network {
        message: format!("invalid google translate url: {e}"),
    })?;
    url.query_pairs_mut()
        .append_pair("client", "gtx")
        .append_pair("sl", "auto")
        .append_pair("tl", target_lang)
        .append_pair("dt", "t");

    let client = resolve_gg_client(proxy, &url)?;

    let mut last_err = String::new();
    for attempt in 0..MAX_ATTEMPTS {
        if *cancel_rx.borrow() != expected_gen {
            return Ok(None);
        }

        let resp_res = tokio::select! {
            biased;
            _ = cancel_rx.changed() => {
                if *cancel_rx.borrow() != expected_gen {
                    return Ok(None);
                }
                continue;
            }
            res = client
                .post(url.clone())
                .form(&[("q", joined.as_str())])
                .send() => res,
        };

        match resp_res {
            Ok(resp) if resp.status().is_success() => {
                let body = resp.text().await.map_err(|e| AppError::Network {
                    message: format!("failed to read google translate response: {e}"),
                })?;
                if *cancel_rx.borrow() != expected_gen {
                    return Ok(None);
                }
                let translated = parse_gg_response(&body);
                let results = split_and_apply_glossary(&translated, bubbles, glossary);
                return Ok(Some(results));
            }
            Ok(resp) => {
                let status = resp.status();
                last_err = format!("google translate HTTP {status}");
                if status.as_u16() != 429 && !status.is_server_error() {
                    return Err(AppError::Network { message: last_err });
                }
            }
            Err(e) => {
                last_err = format!("google translate request failed: {e}");
            }
        }

        if attempt + 1 < MAX_ATTEMPTS {
            let backoff = Duration::from_millis(BASE_BACKOFF_MS.saturating_mul(1_u64 << attempt));
            tokio::select! {
                biased;
                _ = cancel_rx.changed() => {
                    if *cancel_rx.borrow() != expected_gen {
                        return Ok(None);
                    }
                }
                () = tokio::time::sleep(backoff) => {}
            }
        }
    }

    Err(AppError::Network { message: last_err })
}

fn resolve_gg_client(proxy: Option<&ProxyConfig>, url: &url::Url) -> Result<Client, AppError> {
    if let Some(cfg) = proxy
        && let Some((ep, _allow_direct_fallback)) = cfg.resolve_for_url(url)
        && ep.is_configured()
    {
        return get_or_build_proxy_client(&ep);
    }

    DIRECT_GG_CLIENT
        .as_ref()
        .cloned()
        .map_err(|msg| AppError::Network {
            message: msg.clone(),
        })
}

fn get_or_build_proxy_client(ep: &ProxyEndpoint) -> Result<Client, AppError> {
    let key = format!(
        "{}://{}:{}|{}|{}",
        ep.protocol.as_reqwest_scheme(),
        ep.host.trim().to_ascii_lowercase(),
        ep.port,
        ep.username.as_deref().unwrap_or(""),
        ep.password.as_deref().unwrap_or("")
    );
    if let Some(existing) = PROXY_GG_CLIENTS.get(&key) {
        return Ok(existing.value().clone());
    }

    let scheme = ep.protocol.as_reqwest_scheme();
    let proxy_url = format!("{scheme}://{}:{}", ep.host.trim(), ep.port);
    let mut req_proxy = reqwest::Proxy::all(&proxy_url).map_err(|e| AppError::Network {
        message: format!("invalid proxy configuration for google translate: {e}"),
    })?;
    if let Some(user) = ep.username.as_deref().filter(|s| !s.is_empty()) {
        let pass = ep.password.as_deref().unwrap_or("");
        req_proxy = req_proxy.basic_auth(user, pass);
    }

    let built = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0")
        .proxy(req_proxy)
        .build()
        .map_err(|e| AppError::Network {
            message: format!("failed to build proxied google translate HTTP client: {e}"),
        })?;

    if PROXY_GG_CLIENTS.len() >= MAX_PROXY_CLIENTS {
        PROXY_GG_CLIENTS.clear();
    }
    PROXY_GG_CLIENTS.insert(key, built.clone());
    Ok(built)
}

fn parse_gg_response(body: &str) -> String {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(body) else {
        return String::new();
    };
    let Some(sentences) = json.get(0).and_then(serde_json::Value::as_array) else {
        return String::new();
    };
    let mut out = String::new();
    for item in sentences {
        if let Some(chunk) = item.get(0).and_then(serde_json::Value::as_str) {
            out.push_str(chunk);
        }
    }
    out
}

fn split_and_apply_glossary(
    translated: &str,
    bubbles: &[ClusteredBubble],
    glossary: &[GlossaryTerm],
) -> Vec<String> {
    let parts: Vec<&str> = DELIM_SPLIT_RE.split(translated).map(str::trim).collect();
    bubbles
        .iter()
        .enumerate()
        .map(|(idx, bubble)| {
            let raw = parts
                .get(idx)
                .copied()
                .filter(|s| !s.is_empty())
                .unwrap_or(bubble.source_text.as_str());
            apply_glossary_substitution(raw, glossary)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::ai::BubbleRole;
    use crate::services::ai::clustering::bbox_u16_to_normalized_rect;

    fn sample_bubble(id: u32, text: &str) -> ClusteredBubble {
        let bbox = [100, 100, 300, 200];
        ClusteredBubble {
            id,
            bbox,
            rect: bbox_u16_to_normalized_rect(bbox),
            source_text: text.to_owned(),
            role: BubbleRole::Dialogue,
            confidence: 0.9,
        }
    }

    #[test]
    fn parses_gg_json_and_splits_with_glossary() {
        let body = r#"[[["Hello ||| ", "こんにちは ||| "], ["Akira!", "アキラ!"]], null, "ja"]"#;
        let parsed = parse_gg_response(body);
        let bubbles = vec![sample_bubble(1, "こんにちは"), sample_bubble(2, "アキラ")];
        let glossary = vec![GlossaryTerm {
            raw_name: "Akira!".to_owned(),
            translated_name: "Akira-kun!".to_owned(),
            pronouns: "he/him".to_owned(),
            note: String::new(),
        }];
        let out = split_and_apply_glossary(&parsed, &bubbles, &glossary);
        assert_eq!(
            out,
            vec!["Hello", "Akira-kun!"],
            "batch split and glossary applied"
        );
    }

    #[test]
    fn splits_fullwidth_and_spaced_pipe_delimiters_cleanly() {
        let bubbles = vec![
            sample_bubble(1, "一"),
            sample_bubble(2, "二"),
            sample_bubble(3, "三"),
        ];
        let out = split_and_apply_glossary("One ｜ | ｜ Two | | Three", &bubbles, &[]);
        assert_eq!(
            out,
            vec!["One", "Two", "Three"],
            "fullwidth and spaced pipes split into exact bubble count"
        );
    }

    #[tokio::test]
    async fn aborts_immediately_when_generation_mismatches() {
        let (_tx, rx) = watch::channel(2_u64);
        let bubbles = vec![sample_bubble(1, "test")];
        let res = translate_bubbles_gg(None, &bubbles, "en", &[], rx, 1)
            .await
            .expect("cancelled call returns Ok(None)");
        assert!(res.is_none(), "mismatched generation aborts immediately");
    }
}
