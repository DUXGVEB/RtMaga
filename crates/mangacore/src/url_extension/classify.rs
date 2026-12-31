use std::collections::HashSet;

use regex::Regex;
use scraper::{Html, Selector};
use url::Url;

use crate::http::{normalize_url, validate_public_http_url};
use crate::url_extension::{UrlRouteDecision, has_ext_ci};

const UNSUPPORTED_BINARY_SUFFIXES: &[&str] = &[
    ".apk", ".aix", ".wasm", ".cs3", ".zip", ".stt", ".dex", ".jar", ".tgz", ".tar.gz", ".aab",
    ".pbapp",
];

const DIRECT_INDEX_FILENAMES: &[&str] = &[
    "index.pb",
    "index.pb.gz",
    "index.min.json",
    "index.json",
    "manga_index.json",
    "sources.json",
    "versioning.json",
    "repo.json",
    "plugins.json",
    "manifest.json",
    "extension.json",
    "runners.json",
];

const AMBIGUOUS_PATH_HINTS: &[&str] = &[
    "extension",
    "extensions",
    "repo",
    "repos",
    "plugins",
    "source-list",
    "sourcelist",
    "sources-list",
];

const AMBIGUOUS_EXT_TOKENS: &[&str] = &[
    "extension",
    "extensions",
    "repo",
    "repos",
    "plugin",
    "plugins",
    "sourcelist",
];

const STATIC_HOST_PARENT_LABELS: &[&str] = &["github", "gitlab", "pages"];

const EXT_SUBDOMAIN_LABELS: &[&str] = &[
    "ext",
    "extension",
    "extensions",
    "repo",
    "repos",
    "plugin",
    "plugins",
    "source",
    "sources",
    "gist",
];

const EMBEDDED_URL_PARAM_KEYS: &[&str] =
    &["url", "repo", "repourl", "index", "source", "sourceurl"];

const DIRECT_CONTENT_SEGMENTS: &[&str] = &[
    "manga", "comic", "comics", "series", "title", "titles", "chapter", "chapters", "read",
    "reader", "truyen", "chuong", "chap", "webtoon", "manhwa", "manhua",
];

const CODE_RAW_HOSTS: &[&str] = &["raw.githubusercontent.com", "gist.githubusercontent.com"];

const CODE_FORGE_HOSTS: &[&str] = &["github.com", "gitlab.com"];

#[must_use]
pub fn unwrap_embedded_extension_url(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | ',' | ';'));
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || !trimmed.contains("://")
    {
        return None;
    }
    let parsed = Url::parse(trimmed).ok()?;
    if matches!(parsed.scheme(), "http" | "https" | "rtmaga") {
        return None;
    }
    for (key, value) in parsed.query_pairs() {
        let lower_key = key.to_ascii_lowercase();
        if !EMBEDDED_URL_PARAM_KEYS.contains(&lower_key.as_str()) {
            continue;
        }
        let candidate = value.trim();
        if !(candidate.starts_with("http://") || candidate.starts_with("https://")) {
            continue;
        }
        if let Ok(inner) = normalize_url(candidate)
            && validate_public_http_url(&inner).is_ok()
        {
            return Some(inner.into());
        }
    }
    None
}

#[must_use]
pub fn classify_source_bar_url(url: &Url) -> UrlRouteDecision {
    let lower_path = url.path().to_ascii_lowercase();
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let filename = lower_path.rsplit('/').next().unwrap_or("");

    if is_unsupported_binary_path(&lower_path) {
        return UrlRouteDecision::UnsupportedBinaryPackage;
    }
    if is_direct_extension_index(&host, &lower_path, filename) {
        return UrlRouteDecision::ExtensionIndexDirect;
    }
    if is_code_forge_repo_page(&host, &lower_path) {
        return UrlRouteDecision::ExtensionRepoPage;
    }
    if has_ambiguous_extension_hint(&host, &lower_path) {
        return UrlRouteDecision::AmbiguousWeb;
    }
    if is_likely_direct_content_path(&lower_path) {
        return UrlRouteDecision::DirectContent;
    }
    UrlRouteDecision::RegularSourceSite
}

fn is_unsupported_binary_path(lower_path: &str) -> bool {
    if lower_path.ends_with(".pb.gz") {
        return false;
    }
    UNSUPPORTED_BINARY_SUFFIXES
        .iter()
        .any(|ext| lower_path.ends_with(ext))
        || (has_ext_ci(lower_path, &["gz"]) && !lower_path.ends_with(".json.gz"))
}

fn is_forge_branch_path(segments: &[&str]) -> bool {
    segments.len() >= 5 && matches!(segments[2], "src" | "raw") && segments[3] == "branch"
}

fn is_direct_extension_index(host: &str, lower_path: &str, filename: &str) -> bool {
    if has_ext_ci(filename, &["pb", "json"])
        || filename.ends_with(".pb.gz")
        || filename.ends_with(".json.gz")
        || filename.ends_with(".min.json")
        || DIRECT_INDEX_FILENAMES.contains(&filename)
    {
        return true;
    }
    let is_text_ext = has_ext_ci(filename, &["js", "mjs", "cjs"]);
    if !is_text_ext {
        return false;
    }
    let segments: Vec<&str> = lower_path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if CODE_RAW_HOSTS.contains(&host) || is_forge_branch_path(&segments) {
        return true;
    }
    if CODE_FORGE_HOSTS.contains(&host)
        && (lower_path.contains("/blob/")
            || lower_path.contains("/raw/")
            || lower_path.contains("/-/raw/"))
    {
        return true;
    }
    lower_path.contains("/gh/")
}

fn is_code_forge_repo_page(host: &str, lower_path: &str) -> bool {
    let segments: Vec<&str> = lower_path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if is_forge_branch_path(&segments) {
        return true;
    }
    if !CODE_FORGE_HOSTS.contains(&host) {
        return false;
    }
    if segments.len() < 2 {
        return false;
    }
    if segments.len() == 2 {
        return true;
    }
    matches!(segments[2], "tree" | "releases" | "blob" | "raw" | "-")
}

fn is_likely_direct_content_path(lower_path: &str) -> bool {
    let segments: Vec<&str> = lower_path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() < 2 {
        return false;
    }
    DIRECT_CONTENT_SEGMENTS.contains(&segments[0])
}

fn is_static_or_extension_subdomain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').filter(|s| !s.is_empty()).collect();
    if labels.len() < 3 {
        return false;
    }
    if EXT_SUBDOMAIN_LABELS.contains(&labels[0]) {
        return true;
    }
    let parent = labels[labels.len() - 2];
    STATIC_HOST_PARENT_LABELS.contains(&parent)
}

fn has_ambiguous_extension_hint(host: &str, lower_path: &str) -> bool {
    if is_static_or_extension_subdomain(host) {
        return true;
    }
    let trimmed = lower_path.trim_matches('/');
    if trimmed.is_empty() {
        return false;
    }
    trimmed.split('/').any(|seg| {
        AMBIGUOUS_PATH_HINTS.contains(&seg)
            || seg
                .split(['-', '_'])
                .any(|tok| AMBIGUOUS_EXT_TOKENS.contains(&tok))
    })
}

#[must_use]
pub fn rewrite_code_host_to_raw(url: &Url) -> Option<Url> {
    let host = url.host_str()?.to_ascii_lowercase();
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    if host == "github.com" && segments.len() >= 5 && matches!(segments[2], "blob" | "raw") {
        let owner = segments[0];
        let repo = segments[1];
        let rest = segments[3..].join("/");
        let raw = format!("https://raw.githubusercontent.com/{owner}/{repo}/{rest}");
        return Url::parse(&raw).ok();
    }
    if host == "gitlab.com"
        && let Some(pos) = segments.iter().position(|s| *s == "blob")
        && pos >= 2
        && segments.get(pos.saturating_sub(1)) == Some(&"-")
    {
        let mut rewritten = segments;
        rewritten[pos] = "raw";
        let raw = format!("https://gitlab.com/{}", rewritten.join("/"));
        return Url::parse(&raw).ok();
    }
    if segments.len() >= 6 && segments[2] == "src" && segments[3] == "branch" {
        let mut rewritten = segments;
        rewritten[2] = "raw";
        let mut out = url.clone();
        out.set_path(&format!("/{}", rewritten.join("/")));
        return Some(out);
    }
    None
}

#[must_use]
pub fn github_repo_probe_urls(url: &Url) -> Vec<Url> {
    let Some(host) = url.host_str() else {
        return Vec::new();
    };
    if !host.eq_ignore_ascii_case("github.com") {
        return Vec::new();
    }
    let segments: Vec<&str> = url
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if segments.len() < 2 {
        return Vec::new();
    }
    let owner = segments[0];
    let repo = segments[1];
    let branch_hint = if segments.len() >= 4 && segments[2] == "tree" {
        Some(segments[3])
    } else {
        None
    };

    let mut candidates: Vec<String> = Vec::new();
    if let Some(branch) = branch_hint {
        for file in [
            "index.pb",
            "index.min.json",
            "index.json",
            "manga_index.json",
            "sources.json",
            "versioning.json",
            "repo.json",
        ] {
            candidates.push(format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{file}"
            ));
        }
    } else {
        for (branch, file) in [
            ("repo", "index.pb"),
            ("repo", "index.min.json"),
            ("repo", "index.json"),
            ("main", "index.min.json"),
            ("main", "index.json"),
            ("main", "manga_index.json"),
            ("main", "sources.json"),
            ("main", "versioning.json"),
            ("main", "repo.json"),
            ("master", "index.min.json"),
            ("master", "index.json"),
            ("gh-pages", "index.min.json"),
            ("gh-pages", "index.json"),
        ] {
            candidates.push(format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{file}"
            ));
        }
    }

    candidates
        .into_iter()
        .filter_map(|raw| Url::parse(&raw).ok())
        .collect()
}

#[must_use]
pub fn repo_probe_urls(url: &Url) -> Vec<Url> {
    let Some(host) = url.host_str() else {
        return Vec::new();
    };
    if host.eq_ignore_ascii_case("github.com") {
        return github_repo_probe_urls(url);
    }
    let segments: Vec<&str> = url
        .path_segments()
        .map(|it| it.filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    if segments.len() < 2 {
        return Vec::new();
    }
    let owner = segments[0];
    let repo = segments[1];
    let mut candidates: Vec<String> = Vec::new();
    if host.eq_ignore_ascii_case("gitlab.com") {
        for (branch, file) in [
            ("repo", "index.pb"),
            ("repo", "index.min.json"),
            ("main", "index.min.json"),
            ("main", "index.json"),
            ("master", "index.min.json"),
            ("master", "index.json"),
        ] {
            candidates.push(format!(
                "https://gitlab.com/{owner}/{repo}/-/raw/{branch}/{file}"
            ));
        }
    } else if is_forge_branch_path(&segments) {
        let branch = segments[4];
        let origin = url.origin().ascii_serialization();
        for file in [
            "index.pb",
            "index.min.json",
            "index.json",
            "sources.json",
            "versioning.json",
            "repo.json",
        ] {
            candidates.push(format!(
                "{origin}/{owner}/{repo}/raw/branch/{branch}/{file}"
            ));
        }
    }
    candidates
        .into_iter()
        .filter_map(|raw| Url::parse(&raw).ok())
        .collect()
}

#[must_use]
pub fn sibling_index_probe_urls(page_url: &Url) -> Vec<Url> {
    let mut base = page_url.clone();
    base.set_fragment(None);
    base.set_query(None);
    let path = base.path().to_owned();
    let last_seg = path.rsplit('/').next().unwrap_or("");
    if !path.ends_with('/') && !last_seg.contains('.') {
        base.set_path(&format!("{path}/"));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for file in [
        "index.pb",
        "index.min.json",
        "index.json",
        "sources.json",
        "versioning.json",
        "repo.json",
    ] {
        if let Ok(candidate) = base.join(file)
            && validate_public_http_url(&candidate).is_ok()
            && seen.insert(candidate.as_str().to_owned())
        {
            out.push(candidate);
        }
    }
    out
}

fn index_candidate_priority(url: &Url) -> Option<u8> {
    let lower = url.path().to_ascii_lowercase();
    let filename = lower.rsplit('/').next().unwrap_or("");
    if filename == "index.pb" || has_ext_ci(filename, &["pb"]) || filename.ends_with(".pb.gz") {
        return Some(1);
    }
    if filename == "index.min.json" || filename.ends_with(".min.json") {
        return Some(2);
    }
    if filename == "sources.json" || filename == "runners.json" {
        return Some(3);
    }
    if filename == "versioning.json" {
        return Some(4);
    }
    if filename == "repo.json" || filename == "plugins.json" {
        return Some(5);
    }
    if filename == "manga_index.json" || filename == "index.json" {
        return Some(6);
    }
    if has_ext_ci(filename, &["json"]) || filename.ends_with(".json.gz") {
        return Some(7);
    }
    None
}

fn push_discovered_candidate(
    raw: &str,
    base_url: &Url,
    seen: &mut HashSet<String>,
    out: &mut Vec<(u8, Url)>,
) {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | ',' | ';'));
    if trimmed.is_empty() {
        return;
    }
    let unwrapped = unwrap_embedded_extension_url(trimmed);
    let effective = unwrapped.as_deref().unwrap_or(trimmed);
    let resolved = base_url
        .join(effective)
        .ok()
        .or_else(|| normalize_url(effective).ok());
    let Some(mut parsed) = resolved else {
        return;
    };
    if let Some(rewritten) = rewrite_code_host_to_raw(&parsed) {
        parsed = rewritten;
    }
    if validate_public_http_url(&parsed).is_err() {
        return;
    }
    let Some(priority) = index_candidate_priority(&parsed) else {
        return;
    };
    let key = parsed.as_str().to_owned();
    if seen.insert(key) {
        out.push((priority, parsed));
    }
}

#[must_use]
pub fn discover_index_urls_from_html(html: &str, base_url: &Url) -> Vec<Url> {
    let doc = Html::parse_document(html);
    let mut seen = HashSet::new();
    let mut ranked: Vec<(u8, Url)> = Vec::new();

    if let Ok(sel) = Selector::parse("a[href]") {
        for el in doc.select(&sel) {
            if let Some(href) = el.value().attr("href") {
                push_discovered_candidate(href, base_url, &mut seen, &mut ranked);
            }
        }
    }
    if let Ok(sel) = Selector::parse("input[value]") {
        for el in doc.select(&sel) {
            if let Some(val) = el.value().attr("value") {
                push_discovered_candidate(val, base_url, &mut seen, &mut ranked);
            }
        }
    }

    if let Ok(url_re) = Regex::new(
        r#"https?://[^\s"'`<>()\[\]{}]+(?:\.pb(?:\.gz)?|index\.min\.json|manga_index\.json|sources\.json|versioning\.json|repo\.json|plugins\.json|index\.json|runners\.json)"#,
    ) {
        if let Ok(sel) = Selector::parse("code, pre") {
            for el in doc.select(&sel) {
                let text: String = el.text().collect();
                for m in url_re.find_iter(&text) {
                    push_discovered_candidate(m.as_str(), base_url, &mut seen, &mut ranked);
                }
            }
        }
        if ranked.is_empty() {
            for m in url_re.find_iter(html).take(24) {
                push_discovered_candidate(m.as_str(), base_url, &mut seen, &mut ranked);
            }
        }
    }

    ranked.sort_by_key(|(prio, _)| *prio);
    ranked.into_iter().take(8).map(|(_, u)| u).collect()
}
