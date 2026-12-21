#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "url_manga port preserving main.rs structure"
)]

use std::collections::HashSet;
use std::time::Duration;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use reqwest::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http::CancellationToken;
use crate::url_manga::clean_whitespace;
use crate::url_manga::meta::SeriesInfo;

struct RatingProviderSpec {
    display_name: &'static str,
    items_ptr: &'static str,
    title_ptrs: &'static [&'static str],
    rating_score: &'static str,
    max: f64,
    genre_tags: &'static [(&'static str, &'static str)],
    synopsis: &'static str,
    url: &'static str,
    url_prefix: &'static str,
    request_builder: fn(&str) -> (String, Option<Value>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RatingResult {
    pub rating_score: Option<f64>,
    pub genre_tags: Vec<String>,
    pub synopsis: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalRating {
    pub source: String,
    pub score: Option<f64>,
    pub url: Option<String>,
}

fn percent_encode_query(q: &str) -> String {
    utf8_percent_encode(q, NON_ALPHANUMERIC).to_string()
}

const RATING_PROVIDERS: &[RatingProviderSpec] = &[
    RatingProviderSpec {
        display_name: "MyAnimeList",
        items_ptr: "/data",
        title_ptrs: &["/title", "/title_english", "/title_japanese", "/titles"],
        rating_score: "/score",
        max: 10.0,
        genre_tags: &[
            ("/genres", "/name"),
            ("/themes", "/name"),
            ("/demographics", "/name"),
        ],
        synopsis: "/synopsis",
        url: "/url",
        url_prefix: "",
        request_builder: |q| {
            (
                format!(
                    "https://api.jikan.moe/v4/manga?limit=5&q={}",
                    percent_encode_query(q)
                ),
                None,
            )
        },
    },
    RatingProviderSpec {
        display_name: "AniList",
        items_ptr: "/data/Page/media",
        title_ptrs: &["/title", "/synonyms"],
        rating_score: "/averageScore",
        max: 100.0,
        genre_tags: &[("/genres", ""), ("/tags", "/name")],
        synopsis: "/description",
        url: "/siteUrl",
        url_prefix: "",
        request_builder: |q| {
            (
                "https://graphql.anilist.co".to_string(),
                Some(json!({
                    "query": "query($s:String){Page(perPage:5){media(search:$s,type:MANGA){title{romaji english native} synonyms averageScore genres tags{name} description siteUrl}}}",
                    "variables": {"s": q}
                })),
            )
        },
    },
    RatingProviderSpec {
        display_name: "Kitsu",
        items_ptr: "/data",
        title_ptrs: &[
            "/attributes/canonicalTitle",
            "/attributes/titles",
            "/attributes/abbreviatedTitles",
        ],
        rating_score: "/attributes/averageRating",
        max: 100.0,
        genre_tags: &[],
        synopsis: "/attributes/synopsis",
        url: "/attributes/slug",
        url_prefix: "https://kitsu.io/manga/",
        request_builder: |q| {
            (
                format!(
                    "https://kitsu.io/api/edge/manga?page[limit]=5&filter[text]={}",
                    percent_encode_query(q)
                ),
                None,
            )
        },
    },
    RatingProviderSpec {
        display_name: "MangaUpdates",
        items_ptr: "/results",
        title_ptrs: &["/record/title", "/hit_title"],
        rating_score: "/record/bayesian_rating",
        max: 10.0,
        genre_tags: &[("/record/genres", "/genre")],
        synopsis: "/record/description",
        url: "/record/url",
        url_prefix: "",
        request_builder: |q| {
            (
                "https://api.mangaupdates.com/v1/series/search".to_string(),
                Some(json!({"search": q, "perpage": 5})),
            )
        },
    },
];

fn tokenize_title_words(s: &str) -> HashSet<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect()
}

#[expect(
    clippy::cast_precision_loss,
    clippy::as_conversions,
    reason = "token counts are tiny; f64 ratio mirrors main.rs"
)]
fn titles_match_fuzzy(a: &str, b: &str) -> bool {
    let (x, y) = (tokenize_title_words(a), tokenize_title_words(b));
    let n = x.intersection(&y).count();
    n > 0 && n as f64 >= 0.8 * x.len().max(y.len()) as f64
}

fn matches_candidate_titles(q: &[String], r: &[String]) -> bool {
    q.iter().any(|a| r.iter().any(|b| titles_match_fuzzy(a, b)))
}

fn collect_text_leaves(v: &Value, o: &mut Vec<String>) {
    match v {
        Value::String(s) => o.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| collect_text_leaves(x, o)),
        Value::Object(m) => m.values().for_each(|x| collect_text_leaves(x, o)),
        _ => {}
    }
}

fn parse_rating_score(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}

pub fn strip_html_markup(s: &str) -> String {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"<[^>]*>|~!|!~").unwrap());
    clean_whitespace(&r.replace_all(s, " "))
        .replace("&nbsp;", " ")
        .replace("&#039;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_rating_score(d: Option<f64>) -> String {
    d.map_or("-/10".to_string(), |x| format!("{x:.1}/10"))
}

fn parse_provider_entry(
    s: &RatingProviderSpec,
    it: &Value,
    display_name: &[String],
) -> Option<RatingResult> {
    let mut t = Vec::new();
    s.title_ptrs
        .iter()
        .filter_map(|p| it.pointer(p))
        .for_each(|x| collect_text_leaves(x, &mut t));
    if !matches_candidate_titles(display_name, &t) {
        return None;
    }
    let mut genre_tags = Vec::new();
    for (items_ptr, f) in s.genre_tags {
        for x in it
            .pointer(items_ptr)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(n) = x.pointer(f).and_then(Value::as_str) {
                genre_tags.push(n.to_string());
            }
        }
    }
    let query_text = |p: &str| {
        it.pointer(p)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let u = query_text(s.url);
    Some(RatingResult {
        rating_score: parse_rating_score(it.pointer(s.rating_score))
            .filter(|&d| d > 0.0)
            .map(|d| d * 10.0 / s.max),
        genre_tags,
        synopsis: strip_html_markup(&query_text(s.synopsis)),
        url: if u.is_empty() {
            u
        } else {
            format!("{}{}", s.url_prefix, u)
        },
    })
}

async fn query_single_provider(
    c: &Client,
    s: &'static RatingProviderSpec,
    display_name: &[String],
    cancel: &CancellationToken,
) -> Option<RatingResult> {
    for q in display_name.iter().take(2) {
        if cancel.is_cancelled() {
            return None;
        }
        let (u, b) = (s.request_builder)(q);
        let r = match b {
            Some(b) => c
                .post(&u)
                .header(CONTENT_TYPE, "application/json")
                .body(b.to_string()),
            None => c.get(&u),
        };
        let t = r
            .header(ACCEPT, "application/vnd.api+json, application/json")
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .text()
            .await
            .ok()?;
        let Ok(v) = serde_json::from_str::<Value>(&t) else {
            continue;
        };
        if let Some(n) = v
            .pointer(s.items_ptr)
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .find_map(|it| parse_provider_entry(s, it, display_name))
            })
        {
            return Some(n);
        }
    }
    None
}

async fn query_all_providers(
    c: &Client,
    display_name: &[String],
    cancel: &CancellationToken,
) -> Vec<Option<RatingResult>> {
    let display_name: std::sync::Arc<Vec<String>> = std::sync::Arc::new(display_name.to_vec());
    let mut set = tokio::task::JoinSet::new();
    for (i, s) in RATING_PROVIDERS.iter().enumerate() {
        let (c, display_name, cancel) = (
            c.clone(),
            std::sync::Arc::clone(&display_name),
            cancel.clone(),
        );
        set.spawn(async move {
            (
                i,
                query_single_provider(&c, s, &display_name, &cancel).await,
            )
        });
    }
    let mut provider_results: Vec<Option<RatingResult>> = vec![None; RATING_PROVIDERS.len()];
    let deadline = tokio::time::sleep(Duration::from_secs(5));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                set.abort_all();
                break;
            }
            () = &mut deadline => {
                set.abort_all();
                break;
            }
            j = set.join_next() => match j {
                Some(Ok((i, n))) => provider_results[i] = n,
                Some(Err(_)) => {}
                None => break,
            }
        }
    }
    provider_results
}

fn build_search_titles(info: &SeriesInfo) -> Vec<String> {
    let mut display_name: Vec<String> = Vec::new();
    for t in std::iter::once(&info.series_title)
        .chain(&info.display_name)
        .chain(&info.alt_titles_list)
    {
        if t.chars().count() >= 2
            && !display_name
                .iter()
                .any(|x| x.to_lowercase() == t.to_lowercase())
        {
            display_name.push(t.clone());
        }
    }
    display_name.sort_by_key(|t| !t.is_ascii());
    display_name
}

pub async fn enrich_external_ratings(
    c: &Client,
    info: &mut SeriesInfo,
    cancel: &CancellationToken,
) -> Vec<ExternalRating> {
    let display_name = build_search_titles(info);
    if display_name.is_empty() {
        return Vec::new();
    }
    let provider_results = query_all_providers(c, &display_name, cancel).await;
    if info.tags.is_empty() {
        let mut u: Vec<String> = Vec::new();
        for t in provider_results
            .iter()
            .flatten()
            .flat_map(|x| x.genre_tags.iter())
        {
            if !u.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                u.push(t.clone());
            }
        }
        u.truncate(15);
        info.tags = u;
    }
    if info.synopsis.is_empty()
        && let Some(m) = provider_results
            .iter()
            .flatten()
            .map(|x| &x.synopsis)
            .find(|t| !t.is_empty())
    {
        info.synopsis = m.chars().take(1500).collect();
    } else {
        info.synopsis = info.synopsis.chars().take(1500).collect();
    }
    RATING_PROVIDERS
        .iter()
        .zip(&provider_results)
        .map(|(s, k)| ExternalRating {
            source: s.display_name.to_string(),
            score: k.as_ref().and_then(|x| x.rating_score),
            url: k
                .as_ref()
                .filter(|x| !x.url.is_empty())
                .map(|x| x.url.clone()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_provider_entry_per_source() {
        let q = vec!["Solo Leveling".to_string()];
        let ani: Value = serde_json::from_str(r#"{"title":{"romaji":"Ore dake Level Up na Ken","english":"Solo Leveling"},"synonyms":["Only I Level Up"],"averageScore":86,"genres":["Action"],"tags":[{"name":"Dungeon"}],"description":"A<br>story ~!spoiler!~","siteUrl":"https://anilist.co/manga/1"}"#).unwrap();
        let n = parse_provider_entry(&RATING_PROVIDERS[1], &ani, &q).unwrap();
        assert_eq!(format_rating_score(n.rating_score), "8.6/10");
        assert_eq!(n.genre_tags, vec!["Action", "Dungeon"]);
        assert_eq!(n.synopsis, "A story spoiler");
        let mal: Value = serde_json::from_str(r#"{"title":"Solo Leveling","titles":[{"type":"Default","title":"Solo Leveling"}],"score":null,"genres":[{"name":"Action"}],"url":"https://myanimelist.net/manga/2"}"#).unwrap();
        assert_eq!(
            format_rating_score(
                parse_provider_entry(&RATING_PROVIDERS[0], &mal, &q)
                    .unwrap()
                    .rating_score
            ),
            "-/10"
        );
        assert!(
            parse_provider_entry(
                &RATING_PROVIDERS[0],
                &mal,
                &["Solo Leveling Ragnarok".to_string()]
            )
            .is_none()
        );
        let kit: Value = serde_json::from_str(r#"{"attributes":{"canonicalTitle":"Solo Leveling","averageRating":"85.0","slug":"solo-leveling"}}"#).unwrap();
        let k = parse_provider_entry(&RATING_PROVIDERS[2], &kit, &q).unwrap();
        assert_eq!(
            (format_rating_score(k.rating_score), k.url),
            (
                "8.5/10".to_string(),
                "https://kitsu.io/manga/solo-leveling".to_string()
            )
        );
        let mu: Value = serde_json::from_str(r#"{"record":{"title":"Solo Leveling","bayesian_rating":8.4,"genres":[{"genre":"Action"}]},"hit_title":"Solo Leveling"}"#).unwrap();
        assert_eq!(
            format_rating_score(
                parse_provider_entry(&RATING_PROVIDERS[3], &mu, &q)
                    .unwrap()
                    .rating_score
            ),
            "8.4/10"
        );
    }
}
