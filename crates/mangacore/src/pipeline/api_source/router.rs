use std::sync::Arc;

use regex::Regex;
use url::Url;

use crate::pipeline::api_source::config::{
    ApiSourceRegistry, ValidatedApiSource, normalize_api_host,
};
use crate::profile::{ApiEndpointTemplate, LearnedApiTemplates};
use crate::url_manga::meta::is_viewer_or_chapter_url;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApiContentKind {
    Series,
    Chapter,
}

#[derive(Debug, Clone)]
pub struct ParsedApiUrl {
    pub normalized_url: String,
    pub host: String,
    pub path: String,
    pub content_kind: ApiContentKind,
    pub content_id: String,
    pub lang: Option<String>,
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum RoutedApiTarget {
    Config {
        source: Arc<ValidatedApiSource>,
        parsed: ParsedApiUrl,
    },
    DiscoveryRecipe {
        host: String,
        path: String,
        normalized_url: String,
        content_kind: ApiContentKind,
        template: Box<ApiEndpointTemplate>,
    },
}

fn normalize_path(raw_path: &str) -> String {
    let mut out = String::with_capacity(raw_path.len().max(1));
    let mut prev_slash = false;
    for ch in raw_path.chars() {
        if ch == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(ch);
            prev_slash = false;
        }
    }
    if out.is_empty() {
        out.push('/');
    } else if out.len() > 1 && out.ends_with('/') {
        out.pop();
    }
    out
}

fn extract_from_regex(
    re: &Regex,
    path: &str,
    id_group: &str,
    lang_group: Option<&str>,
) -> Option<(String, Option<String>)> {
    let caps = re.captures(path)?;
    let id = caps
        .name(id_group)
        .or_else(|| caps.get(1))
        .map(|m| m.as_str().trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)?;
    let lang = lang_group
        .and_then(|g| caps.name(g))
        .map(|m| m.as_str().trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some((id, lang))
}

#[must_use]
pub fn route_api_url(
    raw_url: &str,
    registry: &ApiSourceRegistry,
    saved_recipe: Option<&LearnedApiTemplates>,
) -> Option<RoutedApiTarget> {
    let mut parsed = Url::parse(raw_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let raw_host = parsed.host_str()?;
    let host = normalize_api_host(raw_host);
    if host.is_empty() {
        return None;
    }
    parsed.set_fragment(None);
    let path = normalize_path(parsed.path());
    let normalized_url = parsed.to_string();

    if let Some(source) = registry.get_exact(&host) {
        if let Some(re) = source.chapter_regex.as_ref()
            && let Some((content_id, lang)) =
                extract_from_regex(re, &path, &source.id_group, source.lang_group.as_deref())
        {
            return Some(RoutedApiTarget::Config {
                source,
                parsed: ParsedApiUrl {
                    normalized_url,
                    host,
                    path,
                    content_kind: ApiContentKind::Chapter,
                    content_id,
                    lang,
                },
            });
        }
        if let Some(re) = source.series_regex.as_ref()
            && let Some((content_id, lang)) =
                extract_from_regex(re, &path, &source.id_group, source.lang_group.as_deref())
        {
            return Some(RoutedApiTarget::Config {
                source,
                parsed: ParsedApiUrl {
                    normalized_url,
                    host,
                    path,
                    content_kind: ApiContentKind::Series,
                    content_id,
                    lang,
                },
            });
        }
        return None;
    }

    if let Some(recipe) = saved_recipe {
        let is_chapter = is_viewer_or_chapter_url(&parsed);
        if is_chapter
            && let Some(tpl) = recipe.chapter_pages.as_ref()
            && !tpl.url_template.trim().is_empty()
        {
            return Some(RoutedApiTarget::DiscoveryRecipe {
                host,
                path,
                normalized_url,
                content_kind: ApiContentKind::Chapter,
                template: Box::new(tpl.clone()),
            });
        }
        if !is_chapter
            && let Some(tpl) = recipe.detail.as_ref()
            && !tpl.url_template.trim().is_empty()
        {
            return Some(RoutedApiTarget::DiscoveryRecipe {
                host,
                path,
                normalized_url,
                content_kind: ApiContentKind::Series,
                template: Box::new(tpl.clone()),
            });
        }
    }

    None
}
