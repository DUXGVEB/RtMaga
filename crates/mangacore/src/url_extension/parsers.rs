use std::collections::HashMap;
use std::io::Read;

use flate2::read::GzDecoder;
use prost::Message;
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
use regex::Regex;
use serde_json::{Map, Value};
use url::Url;

use crate::http::{normalize_url, validate_public_http_url};
use crate::url_extension::{
    ExtensionFormatKind, ExtractedExtensionSource, MAX_DECOMPRESSED_INDEX_BYTES,
    MAX_EXTRACTED_SOURCES, MAX_INDEX_BYTES, MAX_SINGLE_TEXT_FILE_BYTES, MAX_SUB_INDEX_HOPS,
    ParsedExtensionPayload, UrlExtensionError, has_ext_ci,
};

const ASSET_OR_PACKAGE_SUFFIXES: &[&str] = &[
    ".apk", ".aix", ".wasm", ".cs3", ".zip", ".stt", ".dex", ".jar", ".tgz", ".gz", ".pb", ".json",
    ".js", ".mjs", ".cjs", ".ts", ".lua", ".dart", ".png", ".jpg", ".jpeg", ".webp", ".gif",
    ".svg", ".ico", ".avif", ".css", ".md", ".txt", ".xml", ".pbapp",
];

const INFRASTRUCTURE_HOSTS: &[&str] = &[
    "github.com",
    "gitlab.com",
    "raw.githubusercontent.com",
    "gist.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "api.github.com",
];

const EXTERNAL_URL_KEYS: &[&str] = &[
    "baseUrl",
    "baseURL",
    "base_url",
    "websiteBaseURL",
    "websiteBaseUrl",
    "website_base_url",
    "website",
    "siteUrl",
    "site_url",
    "apiBaseUrl",
    "homeUrl",
    "home_url",
    "homepage",
    "webUrl",
    "web_url",
    "mainUrl",
    "hostUrl",
    "domain",
    "host",
    "url",
    "link",
];

const EXTERNAL_URL_ARRAY_KEYS: &[&str] = &[
    "baseUrls",
    "baseURLs",
    "base_urls",
    "urls",
    "domains",
    "mirrors",
    "hosts",
];

const CATALOG_ARRAY_KEYS: &[&str] = &[
    "sources",
    "extensions",
    "plugins",
    "items",
    "repos",
    "entries",
    "runners",
    "data",
    "list",
    "catalog",
    "repositories",
];

const SUB_INDEX_URL_KEYS: &[&str] = &[
    "indexUrl",
    "index_url",
    "sourcesUrl",
    "sources_url",
    "sourceListUrl",
    "source_list_url",
    "manifestUrl",
    "manifest_url",
    "repoUrl",
    "repo_url",
];

#[derive(Clone, PartialEq, Message)]
struct ProtoIndexV2Envelope {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(message, optional, tag = "101")]
    catalog: Option<ProtoIndexV2Catalog>,
}

#[derive(Clone, PartialEq, Message)]
struct ProtoIndexV2Catalog {
    #[prost(message, repeated, tag = "1")]
    extensions: Vec<ProtoIndexV2Extension>,
}

#[derive(Clone, PartialEq, Message)]
struct ProtoIndexV2Extension {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    pkg: String,
    #[prost(string, tag = "4")]
    lang: String,
    #[prost(int32, tag = "7")]
    content_warning: i32,
    #[prost(message, repeated, tag = "8")]
    sources: Vec<ProtoIndexV2Source>,
}

#[derive(Clone, PartialEq, Message)]
struct ProtoIndexV2Source {
    #[prost(int64, tag = "1")]
    id: i64,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    lang: String,
    #[prost(string, tag = "4")]
    base_url: String,
}

#[derive(Clone, PartialEq, Message)]
struct ProtoIndexRoot {
    #[prost(message, repeated, tag = "1")]
    extensions: Vec<ProtoExtensionItem>,
}

#[derive(Clone, PartialEq, Message)]
struct ProtoExtensionItem {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    pkg: String,
    #[prost(string, tag = "3")]
    version: String,
    #[prost(int64, tag = "4")]
    code: i64,
    #[prost(string, tag = "5")]
    lang: String,
    #[prost(string, tag = "6")]
    apk: String,
    #[prost(int32, tag = "7")]
    content_warning: i32,
    #[prost(message, repeated, tag = "8")]
    sources: Vec<ProtoSourceItem>,
}

#[derive(Clone, PartialEq, Message)]
struct ProtoSourceItem {
    #[prost(int64, tag = "1")]
    id: i64,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    base_url: String,
}

#[derive(Debug, Clone)]
struct RawCandidate {
    base_url: String,
    display_name: String,
    lang: String,
    is_nsfw: bool,
    icon_url: Option<String>,
}

pub fn parse_extension_bytes(
    bytes: &[u8],
    source_url: &Url,
) -> Result<ParsedExtensionPayload, UrlExtensionError> {
    if bytes.is_empty() {
        return Err(UrlExtensionError::MalformedIndex(
            "empty payload".to_owned(),
        ));
    }
    if bytes.len() > MAX_INDEX_BYTES {
        return Err(UrlExtensionError::PayloadTooLarge);
    }

    let decompressed = maybe_gunzip_bounded(bytes)?;
    let data = decompressed.as_deref().unwrap_or(bytes);

    let lower_path = source_url.path().to_ascii_lowercase();
    let prefer_proto = has_ext_ci(&lower_path, &["pb"]) || lower_path.ends_with(".pb.gz");

    if !prefer_proto && let Ok(text) = std::str::from_utf8(data) {
        let trimmed = text.trim_start_matches('\u{feff}').trim();
        if trimmed.starts_with('[') || trimmed.starts_with('{') {
            return parse_json_extension_text(trimmed, source_url);
        }
        if looks_like_static_script(trimmed, &lower_path) {
            return parse_static_script_text(trimmed, data.len(), source_url);
        }
    }

    if let Ok(parsed) = parse_proto_binary_index(data) {
        return Ok(parsed);
    }

    if prefer_proto
        && let Ok(text) = std::str::from_utf8(data)
        && (text.trim_start().starts_with('[') || text.trim_start().starts_with('{'))
    {
        return parse_json_extension_text(text.trim(), source_url);
    }

    Err(UrlExtensionError::MalformedIndex(
        "unrecognized extension index format".to_owned(),
    ))
}

fn maybe_gunzip_bounded(bytes: &[u8]) -> Result<Option<Vec<u8>>, UrlExtensionError> {
    if bytes.len() < 2 || bytes[0] != 0x1f || bytes[1] != 0x8b {
        return Ok(None);
    }
    let limit = u64::try_from(MAX_DECOMPRESSED_INDEX_BYTES.saturating_add(1)).unwrap_or(u64::MAX);
    let mut decoder = GzDecoder::new(bytes).take(limit);
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| UrlExtensionError::DecompressionFailed(e.to_string()))?;
    if out.len() > MAX_DECOMPRESSED_INDEX_BYTES {
        return Err(UrlExtensionError::PayloadTooLarge);
    }
    Ok(Some(out))
}

fn looks_like_static_script(trimmed: &str, lower_path: &str) -> bool {
    if trimmed.starts_with('<') {
        return false;
    }
    has_ext_ci(lower_path, &["js", "mjs", "cjs"])
        || trimmed.contains("baseUrl")
        || trimmed.contains("apiBaseUrl")
        || trimmed.contains("websiteBaseURL")
}

fn parse_static_script_text(
    text: &str,
    byte_len: usize,
    source_url: &Url,
) -> Result<ParsedExtensionPayload, UrlExtensionError> {
    if byte_len > MAX_SINGLE_TEXT_FILE_BYTES {
        return Err(UrlExtensionError::PayloadTooLarge);
    }
    let url_re = Regex::new(
        r#"(?i)(?:baseUrl|baseURL|base_url|apiBaseUrl|websiteBaseURL|website|siteUrl|mainUrl)\s*[:=]\s*["'`](https?://[^"'`\s]+)["'`]"#,
    )
    .map_err(|e| UrlExtensionError::MalformedIndex(e.to_string()))?;
    let name_re = Regex::new(r#"(?i)\bname\s*[:=]\s*["'`]([^"'`\r\n]{2,80})["'`]"#)
        .map_err(|e| UrlExtensionError::MalformedIndex(e.to_string()))?;
    let lang_re = Regex::new(r#"(?i)\b(?:lang|language)\s*[:=]\s*["'`]([a-zA-Z_-]{2,12})["'`]"#)
        .map_err(|e| UrlExtensionError::MalformedIndex(e.to_string()))?;

    let script_name = name_re
        .captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_owned());
    let script_lang = lang_re
        .captures(text)
        .and_then(|c| c.get(1))
        .map_or_else(|| "all".to_owned(), |m| normalize_lang(m.as_str()));

    let mut raw = Vec::new();
    for cap in url_re.captures_iter(text).take(32) {
        if let Some(m) = cap.get(1) {
            raw.push(RawCandidate {
                base_url: m.as_str().to_owned(),
                display_name: script_name.clone().unwrap_or_default(),
                lang: script_lang.clone(),
                is_nsfw: false,
                icon_url: None,
            });
        }
    }

    let sources = sanitize_and_dedupe_sources(raw, Some(source_url));
    if sources.is_empty() {
        return Err(UrlExtensionError::NoExternalUrls { entry_count: 1 });
    }
    Ok(ParsedExtensionPayload::Sources {
        repo_name: script_name,
        format_kind: ExtensionFormatKind::SingleTextManifest,
        sources,
    })
}

fn parse_proto_binary_index(data: &[u8]) -> Result<ParsedExtensionPayload, UrlExtensionError> {
    let mut repo_name: Option<String> = None;
    let mut raw = Vec::new();

    if let Ok(env) = ProtoIndexV2Envelope::decode(data)
        && let Some(cat) = env.catalog
        && !cat.extensions.is_empty()
    {
        let clean_repo = env.name.trim();
        if !clean_repo.is_empty() {
            repo_name = Some(clean_repo.to_owned());
        }
        for ext in cat.extensions {
            let ext_nsfw = ext.content_warning >= 3;
            let ext_lang = normalize_lang(&ext.lang);
            for src in ext.sources {
                if !src.base_url.trim().is_empty() {
                    let name = if src.name.trim().is_empty() {
                        ext.name.clone()
                    } else {
                        src.name
                    };
                    let lang = if src.lang.trim().is_empty() {
                        ext_lang.clone()
                    } else {
                        normalize_lang(&src.lang)
                    };
                    raw.push(RawCandidate {
                        base_url: src.base_url,
                        display_name: name,
                        lang,
                        is_nsfw: ext_nsfw,
                        icon_url: None,
                    });
                }
            }
        }
    }

    if raw.is_empty()
        && let Ok(root) = ProtoIndexRoot::decode(data)
    {
        for ext in root.extensions {
            let ext_nsfw = ext.content_warning >= 2;
            let ext_lang = normalize_lang(&ext.lang);
            for src in ext.sources {
                if !src.base_url.trim().is_empty() {
                    let name = if src.name.trim().is_empty() {
                        ext.name.clone()
                    } else {
                        src.name
                    };
                    raw.push(RawCandidate {
                        base_url: src.base_url,
                        display_name: name,
                        lang: ext_lang.clone(),
                        is_nsfw: ext_nsfw,
                        icon_url: None,
                    });
                }
            }
        }
    }

    if raw.is_empty() {
        walk_proto_wire_for_sources(data, 0, None, "all", AdultFlag::Safe, &mut raw);
    }

    let sources = sanitize_and_dedupe_sources(raw, None);
    if sources.is_empty() {
        return Err(UrlExtensionError::MalformedIndex(
            "binary protobuf index contained no valid external source URLs".to_owned(),
        ));
    }

    Ok(ParsedExtensionPayload::Sources {
        repo_name,
        format_kind: ExtensionFormatKind::ProtoBinaryIndex,
        sources,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdultFlag {
    Safe,
    Adult,
}

fn walk_proto_wire_for_sources(
    mut slice: &[u8],
    depth: u8,
    parent_name: Option<&str>,
    parent_lang: &str,
    parent_nsfw: AdultFlag,
    out: &mut Vec<RawCandidate>,
) {
    if depth > 6 || slice.is_empty() || out.len() >= MAX_EXTRACTED_SOURCES.saturating_mul(2) {
        return;
    }

    let mut strings: Vec<String> = Vec::new();
    let mut nested_chunks: Vec<&[u8]> = Vec::new();
    let mut detected_nsfw = parent_nsfw;
    let ctx = DecodeContext::default();

    while !slice.is_empty() {
        let Ok((tag, wire_type)) = decode_key(&mut slice) else {
            return;
        };
        match wire_type {
            WireType::LengthDelimited => {
                let Ok(len_u64) = decode_varint(&mut slice) else {
                    return;
                };
                let Ok(len) = usize::try_from(len_u64) else {
                    return;
                };
                if len > slice.len() {
                    return;
                }
                let (chunk, rest) = slice.split_at(len);
                slice = rest;
                if let Ok(text) = std::str::from_utf8(chunk)
                    && is_clean_utf8_field(text)
                {
                    strings.push(text.trim().to_owned());
                } else if len >= 6 {
                    nested_chunks.push(chunk);
                }
            }
            WireType::Varint => {
                let Ok(val) = decode_varint(&mut slice) else {
                    return;
                };
                if tag == 7 && (val == 2 || val == 3) {
                    detected_nsfw = AdultFlag::Adult;
                }
            }
            WireType::SixtyFourBit
            | WireType::ThirtyTwoBit
            | WireType::StartGroup
            | WireType::EndGroup => {
                if skip_field(wire_type, tag, &mut slice, ctx.clone()).is_err() {
                    return;
                }
            }
        }
    }

    let mut urls: Vec<&str> = Vec::new();
    let mut labels: Vec<&str> = Vec::new();
    let mut lang_hint: Option<&str> = None;

    for s in &strings {
        if s.starts_with("http://") || s.starts_with("https://") {
            urls.push(s.as_str());
        } else if is_lang_code_token(s) {
            lang_hint = Some(s.as_str());
        } else if !looks_like_pkg_or_file(s) && s.len() >= 2 && s.len() <= 96 {
            labels.push(s.as_str());
        }
    }

    let effective_lang = lang_hint.map_or_else(|| parent_lang.to_owned(), normalize_lang);
    let effective_name = labels.first().copied().or(parent_name);

    for u in urls {
        out.push(RawCandidate {
            base_url: u.to_owned(),
            display_name: effective_name.unwrap_or("").to_owned(),
            lang: effective_lang.clone(),
            is_nsfw: detected_nsfw == AdultFlag::Adult,
            icon_url: None,
        });
    }

    for chunk in nested_chunks {
        walk_proto_wire_for_sources(
            chunk,
            depth.saturating_add(1),
            effective_name,
            &effective_lang,
            detected_nsfw,
            out,
        );
    }
}

fn is_clean_utf8_field(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| !c.is_control() || c == '\t')
}

fn is_lang_code_token(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower == "all"
        || lower == "multi"
        || (lower.len() == 2 && lower.chars().all(|c| c.is_ascii_lowercase()))
        || (lower.len() == 5
            && matches!(lower.as_bytes().get(2), Some(b'-' | b'_'))
            && lower[..2].chars().all(|c| c.is_ascii_lowercase())
            && lower[3..].chars().all(|c| c.is_ascii_lowercase()))
}

fn looks_like_pkg_or_file(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    has_ext_ci(&lower, &["apk", "png", "jpg", "wasm"])
        || (lower.matches('.').count() >= 2 && !lower.contains(' '))
}

fn parse_json_extension_text(
    text: &str,
    source_url: &Url,
) -> Result<ParsedExtensionPayload, UrlExtensionError> {
    let root: Value =
        serde_json::from_str(text).map_err(|e| UrlExtensionError::MalformedIndex(e.to_string()))?;
    match &root {
        Value::Array(items) => parse_json_array(items, None, source_url),
        Value::Object(map) => parse_json_object(map, source_url),
        _ => Err(UrlExtensionError::MalformedIndex(
            "root JSON must be an array or object".to_owned(),
        )),
    }
}

fn parse_json_object(
    map: &Map<String, Value>,
    source_url: &Url,
) -> Result<ParsedExtensionPayload, UrlExtensionError> {
    let repo_name = extract_str(
        map,
        &["name", "listName", "repoName", "repositoryName", "title"],
    )
    .or_else(|| {
        map.get("meta")
            .and_then(Value::as_object)
            .and_then(|m| extract_str(m, &["name", "title"]))
    });

    if let Some(plugin_lists) = map.get("pluginLists").and_then(Value::as_array) {
        let urls: Vec<String> = plugin_lists
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|raw| resolve_public_http(raw, source_url))
            .take(MAX_SUB_INDEX_HOPS)
            .collect();
        if !urls.is_empty() {
            return Ok(ParsedExtensionPayload::SubIndexUrls { repo_name, urls });
        }
    }

    for key in CATALOG_ARRAY_KEYS {
        if let Some(items) = map.get(*key).and_then(Value::as_array) {
            return parse_json_catalog_items(
                items,
                repo_name,
                ExtensionFormatKind::CatalogObjectJson,
                source_url,
            );
        }
    }

    let pointer_urls = collect_sub_index_urls(map, source_url);
    if !pointer_urls.is_empty() {
        return Ok(ParsedExtensionPayload::SubIndexUrls {
            repo_name,
            urls: pointer_urls,
        });
    }

    let mut raw = Vec::new();
    collect_entry_candidates(map, source_url, &mut raw);
    let sources = sanitize_and_dedupe_sources(raw, Some(source_url));
    if sources.is_empty() {
        return Err(UrlExtensionError::MalformedIndex(
            "JSON object contains no recognized extension entries or external URLs".to_owned(),
        ));
    }
    Ok(ParsedExtensionPayload::Sources {
        repo_name,
        format_kind: ExtensionFormatKind::SingleTextManifest,
        sources,
    })
}

fn parse_json_array(
    items: &[Value],
    repo_name: Option<String>,
    source_url: &Url,
) -> Result<ParsedExtensionPayload, UrlExtensionError> {
    if items.is_empty() {
        return Err(UrlExtensionError::MalformedIndex(
            "repository index array is empty".to_owned(),
        ));
    }
    let has_nested = items.iter().any(|v| {
        v.as_object()
            .and_then(|o| o.get("sources"))
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
    });
    let format_kind = if has_nested {
        ExtensionFormatKind::NestedSourcesJson
    } else {
        ExtensionFormatKind::FlatSourceJson
    };
    parse_json_catalog_items(items, repo_name, format_kind, source_url)
}

fn parse_json_catalog_items(
    items: &[Value],
    repo_name: Option<String>,
    format_kind: ExtensionFormatKind,
    source_url: &Url,
) -> Result<ParsedExtensionPayload, UrlExtensionError> {
    if items.is_empty() {
        return Err(UrlExtensionError::MalformedIndex(
            "repository index contains no entries".to_owned(),
        ));
    }
    let mut raw = Vec::new();
    let mut entry_count = 0usize;

    for item in items {
        let Some(obj) = item.as_object() else {
            continue;
        };
        entry_count = entry_count.saturating_add(1);
        if is_explicit_non_comic_entry(obj) {
            continue;
        }
        collect_entry_candidates(obj, source_url, &mut raw);
    }

    let sources = sanitize_and_dedupe_sources(raw, Some(source_url));
    if sources.is_empty() {
        if entry_count > 0 {
            return Ok(ParsedExtensionPayload::NoExternalUrlsInIndex {
                repo_name,
                entry_count,
            });
        }
        return Err(UrlExtensionError::MalformedIndex(
            "no recognizable extension entries were found".to_owned(),
        ));
    }

    Ok(ParsedExtensionPayload::Sources {
        repo_name,
        format_kind,
        sources,
    })
}

fn is_explicit_non_comic_entry(obj: &Map<String, Value>) -> bool {
    if obj.get("isManga").and_then(Value::as_bool) == Some(false) {
        return true;
    }
    if let Some(item_type) = obj.get("itemType").and_then(Value::as_u64)
        && item_type != 0
    {
        return true;
    }
    if let Some(media) = extract_str(obj, &["itemType", "mediaType", "type"]) {
        let lower = media.to_ascii_lowercase();
        if matches!(lower.as_str(), "anime" | "video" | "movie" | "tv" | "audio") {
            return true;
        }
    }
    false
}

fn collect_entry_candidates(obj: &Map<String, Value>, repo_url: &Url, out: &mut Vec<RawCandidate>) {
    let parent_name =
        extract_str(obj, &["name", "displayName", "sourceName", "title", "id"]).unwrap_or_default();
    let parent_lang = extract_lang(obj);
    let parent_nsfw = extract_nsfw(obj);
    let parent_icon = extract_icon_url(obj, repo_url);

    let mut pushed_nested = false;
    if let Some(nested) = obj.get("sources").and_then(Value::as_array) {
        for sub in nested {
            let Some(sub_obj) = sub.as_object() else {
                continue;
            };
            if let Some(raw_url) = extract_external_url_field(sub_obj) {
                let name = extract_str(sub_obj, &["name", "displayName", "title"])
                    .unwrap_or_else(|| parent_name.clone());
                let lang = extract_lang_opt(sub_obj).unwrap_or_else(|| parent_lang.clone());
                let is_nsfw = parent_nsfw || extract_nsfw(sub_obj);
                let icon_url = extract_icon_url(sub_obj, repo_url).or_else(|| parent_icon.clone());
                out.push(RawCandidate {
                    base_url: raw_url,
                    display_name: name,
                    lang,
                    is_nsfw,
                    icon_url,
                });
                pushed_nested = true;
            }
        }
    }

    if !pushed_nested && let Some(raw_url) = extract_external_url_field(obj) {
        out.push(RawCandidate {
            base_url: raw_url,
            display_name: parent_name,
            lang: parent_lang,
            is_nsfw: parent_nsfw,
            icon_url: parent_icon,
        });
    }
}

fn collect_sub_index_urls(map: &Map<String, Value>, source_url: &Url) -> Vec<String> {
    let mut urls = Vec::new();
    for key in SUB_INDEX_URL_KEYS {
        match map.get(*key) {
            Some(Value::String(raw)) => {
                if let Some(resolved) = resolve_public_http(raw, source_url) {
                    urls.push(resolved);
                }
            }
            Some(Value::Array(arr)) => {
                for item in arr {
                    if let Some(raw) = item.as_str()
                        && let Some(resolved) = resolve_public_http(raw, source_url)
                    {
                        urls.push(resolved);
                    }
                }
            }
            _ => {}
        }
        if urls.len() >= MAX_SUB_INDEX_HOPS {
            urls.truncate(MAX_SUB_INDEX_HOPS);
            break;
        }
    }
    urls
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageSuffixPolicy {
    AllowAny,
    RejectPackages,
}

fn pick_valid_url_from_raw(raw: &str, policy: PackageSuffixPolicy) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parts = if trimmed.contains(',') {
        trimmed.split(',').collect::<Vec<_>>()
    } else {
        vec![trimmed]
    };
    for part in parts {
        let candidate = part.trim();
        if candidate.is_empty() {
            continue;
        }
        if policy == PackageSuffixPolicy::RejectPackages
            && looks_like_package_or_repo_url(candidate)
        {
            continue;
        }
        if let Ok(parsed) = normalize_url(candidate)
            && validate_public_http_url(&parsed).is_ok()
        {
            return Some(candidate.to_owned());
        }
    }
    None
}

fn extract_external_url_field(obj: &Map<String, Value>) -> Option<String> {
    for key in EXTERNAL_URL_KEYS {
        if let Some(raw) = obj.get(*key).and_then(Value::as_str) {
            let policy = if matches!(*key, "url" | "link") {
                PackageSuffixPolicy::RejectPackages
            } else {
                PackageSuffixPolicy::AllowAny
            };
            if let Some(valid) = pick_valid_url_from_raw(raw, policy) {
                return Some(valid);
            }
        }
    }
    for key in EXTERNAL_URL_ARRAY_KEYS {
        if let Some(arr) = obj.get(*key).and_then(Value::as_array) {
            for item in arr {
                if let Some(raw) = item.as_str()
                    && let Some(valid) =
                        pick_valid_url_from_raw(raw, PackageSuffixPolicy::RejectPackages)
                {
                    return Some(valid);
                }
            }
        }
    }
    None
}

fn looks_like_package_or_repo_url(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    let without_query = lower.split(['?', '#']).next().unwrap_or(&lower);
    ASSET_OR_PACKAGE_SUFFIXES
        .iter()
        .any(|ext| without_query.ends_with(ext))
}

fn extract_str(obj: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        obj.get(*k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}

fn extract_lang_opt(obj: &Map<String, Value>) -> Option<String> {
    if let Some(s) = extract_str(obj, &["lang", "language", "locale"]) {
        return Some(normalize_lang(&s));
    }
    obj.get("languages")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_str)
        .map(normalize_lang)
}

fn extract_lang(obj: &Map<String, Value>) -> String {
    extract_lang_opt(obj).unwrap_or_else(|| "all".to_owned())
}

fn normalize_lang(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "multi" {
        return "all".to_owned();
    }
    trimmed
}

fn extract_nsfw(obj: &Map<String, Value>) -> bool {
    if obj.get("isNsfw").and_then(Value::as_bool) == Some(true)
        || obj.get("nsfw").and_then(Value::as_bool) == Some(true)
    {
        return true;
    }
    if obj
        .get("nsfw")
        .and_then(Value::as_u64)
        .is_some_and(|v| v > 0)
        || obj
            .get("rating")
            .and_then(Value::as_u64)
            .is_some_and(|v| v >= 2)
    {
        return true;
    }
    if let Some(rating) = extract_str(obj, &["contentRating", "rating"]) {
        let lower = rating.to_ascii_lowercase();
        if matches!(lower.as_str(), "adult" | "nsfw" | "mature" | "18+") {
            return true;
        }
    }
    false
}

fn extract_icon_url(obj: &Map<String, Value>, repo_url: &Url) -> Option<String> {
    let raw = extract_str(obj, &["iconUrl", "icon", "thumbnail"])?;
    resolve_public_http(&raw, repo_url)
}

fn resolve_public_http(raw: &str, base_url: &Url) -> Option<String> {
    let parsed = base_url
        .join(raw.trim())
        .ok()
        .or_else(|| normalize_url(raw).ok())?;
    validate_public_http_url(&parsed).ok()?;
    Some(parsed.into())
}

#[must_use]
pub fn deduplicate_extracted_sources(
    items: Vec<ExtractedExtensionSource>,
    repo_url: Option<&Url>,
) -> Vec<ExtractedExtensionSource> {
    let raw = items
        .into_iter()
        .map(|s| RawCandidate {
            base_url: s.base_url,
            display_name: s.display_name,
            lang: s.lang,
            is_nsfw: s.is_nsfw,
            icon_url: s.icon_url,
        })
        .collect();
    sanitize_and_dedupe_sources(raw, repo_url)
}

#[must_use]
fn sanitize_and_dedupe_sources(
    raw: Vec<RawCandidate>,
    repo_url: Option<&Url>,
) -> Vec<ExtractedExtensionSource> {
    let repo_host = repo_url.and_then(|u| u.host_str().map(str::to_ascii_lowercase));
    let mut dedup: HashMap<String, ExtractedExtensionSource> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for cand in raw {
        let Some(mut parsed) = normalize_url(&cand.base_url).ok() else {
            continue;
        };
        if validate_public_http_url(&parsed).is_err() {
            continue;
        }
        let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
            continue;
        };
        if is_rejected_external_site(&parsed, &host, repo_host.as_deref()) {
            continue;
        }

        parsed.set_fragment(None);
        parsed.set_query(None);
        let trimmed_path = parsed.path().trim_end_matches('/');
        let base_url = if trimmed_path.is_empty() {
            format!(
                "{}://{}{}",
                parsed.scheme(),
                host_with_port(&parsed, &host),
                ""
            )
        } else {
            format!(
                "{}://{}{}",
                parsed.scheme(),
                host_with_port(&parsed, &host),
                trimmed_path
            )
        };
        let key = format!(
            "{}{}",
            host_with_port(&parsed, &host),
            trimmed_path.to_ascii_lowercase()
        );
        let display_name = if cand.display_name.trim().is_empty() {
            host.clone()
        } else {
            cand.display_name.trim().to_owned()
        };

        if let Some(existing) = dedup.get_mut(&key) {
            if existing.display_name == existing.host && display_name != host {
                existing.display_name = display_name;
            }
            if existing.lang == "all" && cand.lang != "all" {
                existing.lang = cand.lang;
            }
            existing.is_nsfw |= cand.is_nsfw;
            if existing.icon_url.is_none() {
                existing.icon_url = cand.icon_url;
            }
        } else {
            if order.len() >= MAX_EXTRACTED_SOURCES {
                break;
            }
            order.push(key.clone());
            dedup.insert(
                key,
                ExtractedExtensionSource {
                    base_url,
                    display_name,
                    host,
                    lang: cand.lang,
                    is_nsfw: cand.is_nsfw,
                    icon_url: cand.icon_url,
                },
            );
        }
    }

    order.into_iter().filter_map(|k| dedup.remove(&k)).collect()
}

fn host_with_port(url: &Url, lower_host: &str) -> String {
    match url.port() {
        Some(port) => format!("{lower_host}:{port}"),
        None => lower_host.to_owned(),
    }
}

fn is_rejected_external_site(url: &Url, lower_host: &str, repo_host: Option<&str>) -> bool {
    if INFRASTRUCTURE_HOSTS.contains(&lower_host) || lower_host.ends_with(".githubusercontent.com")
    {
        return true;
    }
    let lower_path = url.path().to_ascii_lowercase();
    if ASSET_OR_PACKAGE_SUFFIXES
        .iter()
        .any(|ext| lower_path.ends_with(ext))
    {
        return true;
    }
    if let Some(rh) = repo_host
        && rh == lower_host
        && (lower_path.contains("/apk/")
            || lower_path.contains("/icons/")
            || lower_path.contains("/sources/"))
    {
        return true;
    }
    false
}
