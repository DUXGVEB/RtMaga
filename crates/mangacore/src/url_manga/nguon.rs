#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "url_manga port preserving main.rs structure"
)]

//! External metadata sources (`MyAnimeList` via Jikan, `AniList`, `Kitsu`,
//! `MangaUpdates`): rating, genres/tags, synopsis and a link for a series name.

use std::collections::HashSet;
use std::time::Duration;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use reqwest::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::http::CancellationToken;
use crate::url_manga::meta::ThongTinTruyen;
use crate::url_manga::sach;

/// One source definition: where the result list lives and how to read an item.
struct Cau {
    ten: &'static str,
    ds: &'static str,
    ten_con: &'static [&'static str],
    diem: &'static str,
    max: f64,
    tag: &'static [(&'static str, &'static str)],
    mo_ta: &'static str,
    url: &'static str,
    tt: &'static str,
    yc: fn(&str) -> (String, Option<Value>),
}

/// Parsed answer of one source.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Nguon {
    /// Score normalised to 0..=10.
    pub diem: Option<f64>,
    pub tag: Vec<String>,
    pub mo_ta: String,
    pub url: String,
}

/// Rating row persisted with a manga and sent to the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalRating {
    pub source: String,
    /// Score normalised to 0..=10, `None` when the source has no score.
    pub score: Option<f64>,
    pub url: Option<String>,
}

fn ma(q: &str) -> String {
    utf8_percent_encode(q, NON_ALPHANUMERIC).to_string()
}

const NGUON: &[Cau] = &[
    Cau {
        ten: "MyAnimeList",
        ds: "/data",
        ten_con: &["/title", "/title_english", "/title_japanese", "/titles"],
        diem: "/score",
        max: 10.0,
        tag: &[
            ("/genres", "/name"),
            ("/themes", "/name"),
            ("/demographics", "/name"),
        ],
        mo_ta: "/synopsis",
        url: "/url",
        tt: "",
        yc: |q| {
            (
                format!("https://api.jikan.moe/v4/manga?limit=5&q={}", ma(q)),
                None,
            )
        },
    },
    Cau {
        ten: "AniList",
        ds: "/data/Page/media",
        ten_con: &["/title", "/synonyms"],
        diem: "/averageScore",
        max: 100.0,
        tag: &[("/genres", ""), ("/tags", "/name")],
        mo_ta: "/description",
        url: "/siteUrl",
        tt: "",
        yc: |q| {
            (
                "https://graphql.anilist.co".to_string(),
                Some(json!({
                    "query": "query($s:String){Page(perPage:5){media(search:$s,type:MANGA){title{romaji english native} synonyms averageScore genres tags{name} description siteUrl}}}",
                    "variables": {"s": q}
                })),
            )
        },
    },
    Cau {
        ten: "Kitsu",
        ds: "/data",
        ten_con: &[
            "/attributes/canonicalTitle",
            "/attributes/titles",
            "/attributes/abbreviatedTitles",
        ],
        diem: "/attributes/averageRating",
        max: 100.0,
        tag: &[],
        mo_ta: "/attributes/synopsis",
        url: "/attributes/slug",
        tt: "https://kitsu.io/manga/",
        yc: |q| {
            (
                format!(
                    "https://kitsu.io/api/edge/manga?page[limit]=5&filter[text]={}",
                    ma(q)
                ),
                None,
            )
        },
    },
    Cau {
        ten: "MangaUpdates",
        ds: "/results",
        ten_con: &["/record/title", "/hit_title"],
        diem: "/record/bayesian_rating",
        max: 10.0,
        tag: &[("/record/genres", "/genre")],
        mo_ta: "/record/description",
        url: "/record/url",
        tt: "",
        yc: |q| {
            (
                "https://api.mangaupdates.com/v1/series/search".to_string(),
                Some(json!({"search": q, "perpage": 5})),
            )
        },
    },
];

fn bo_tu(s: &str) -> HashSet<String> {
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
fn giong(a: &str, b: &str) -> bool {
    let (x, y) = (bo_tu(a), bo_tu(b));
    let n = x.intersection(&y).count();
    n > 0 && n as f64 >= 0.8 * x.len().max(y.len()) as f64
}

fn khop_ten(q: &[String], r: &[String]) -> bool {
    q.iter().any(|a| r.iter().any(|b| giong(a, b)))
}

/// Collect every string leaf of a JSON value.
fn la(v: &Value, o: &mut Vec<String>) {
    match v {
        Value::String(s) => o.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| la(x, o)),
        Value::Object(m) => m.values().for_each(|x| la(x, o)),
        _ => {}
    }
}

fn diem_so(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}

/// Strip HTML tags and spoiler markers from a synopsis.
pub fn go_html(s: &str) -> String {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let r = R.get_or_init(|| Regex::new(r"<[^>]*>|~!|!~").unwrap());
    sach(&r.replace_all(s, " "))
        .replace("&nbsp;", " ")
        .replace("&#039;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Format a normalised score as `8.6/10`, or `-/10` when absent.
pub fn diem_chuoi(d: Option<f64>) -> String {
    d.map_or("-/10".to_string(), |x| format!("{x:.1}/10"))
}

fn doc_item(s: &Cau, it: &Value, ten: &[String]) -> Option<Nguon> {
    let mut t = Vec::new();
    s.ten_con
        .iter()
        .filter_map(|p| it.pointer(p))
        .for_each(|x| la(x, &mut t));
    if !khop_ten(ten, &t) {
        return None;
    }
    let mut tag = Vec::new();
    for (ds, f) in s.tag {
        for x in it
            .pointer(ds)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(n) = x.pointer(f).and_then(Value::as_str) {
                tag.push(n.to_string());
            }
        }
    }
    let chuoi = |p: &str| {
        it.pointer(p)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let u = chuoi(s.url);
    Some(Nguon {
        diem: diem_so(it.pointer(s.diem))
            .filter(|&d| d > 0.0)
            .map(|d| d * 10.0 / s.max),
        tag,
        mo_ta: go_html(&chuoi(s.mo_ta)),
        url: if u.is_empty() {
            u
        } else {
            format!("{}{}", s.tt, u)
        },
    })
}

async fn tra(
    c: &Client,
    s: &'static Cau,
    ten: &[String],
    cancel: &CancellationToken,
) -> Option<Nguon> {
    for q in ten.iter().take(4) {
        if cancel.is_cancelled() {
            return None;
        }
        let (u, b) = (s.yc)(q);
        let r = match b {
            Some(b) => c
                .post(&u)
                .header(CONTENT_TYPE, "application/json")
                .body(b.to_string()),
            None => c.get(&u),
        };
        let t = r
            .header(ACCEPT, "application/vnd.api+json, application/json")
            .timeout(Duration::from_secs(8))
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
            .pointer(s.ds)
            .and_then(Value::as_array)
            .and_then(|a| a.iter().find_map(|it| doc_item(s, it, ten)))
        {
            return Some(n);
        }
    }
    None
}

/// Query all sources in parallel; result order matches `NGUON`.
async fn tra_het(c: &Client, ten: &[String], cancel: &CancellationToken) -> Vec<Option<Nguon>> {
    let ten: std::sync::Arc<Vec<String>> = std::sync::Arc::new(ten.to_vec());
    let mut set = tokio::task::JoinSet::new();
    for (i, s) in NGUON.iter().enumerate() {
        let (c, ten, cancel) = (c.clone(), std::sync::Arc::clone(&ten), cancel.clone());
        set.spawn(async move { (i, tra(&c, s, &ten, &cancel).await) });
    }
    let mut kq: Vec<Option<Nguon>> = vec![None; NGUON.len()];
    while let Some(j) = set.join_next().await {
        if let Ok((i, n)) = j {
            kq[i] = n;
        }
    }
    kq
}

/// Names to search with: series names first, then alternatives, ASCII last
/// to the front (APIs match romanised titles best), deduplicated.
fn ten_tim_kiem(info: &ThongTinTruyen) -> Vec<String> {
    let mut ten: Vec<String> = Vec::new();
    for t in std::iter::once(&info.tieu_de)
        .chain(&info.ten)
        .chain(&info.ten_khac)
    {
        if t.chars().count() >= 2 && !ten.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
            ten.push(t.clone());
        }
    }
    ten.sort_by_key(|t| !t.is_ascii());
    ten
}

/// Look the series up in every external source. Fills `info.tags` and
/// `info.mo_ta` when the page had none and returns one rating row per source.
pub async fn bo_sung_nguon(
    c: &Client,
    info: &mut ThongTinTruyen,
    cancel: &CancellationToken,
) -> Vec<ExternalRating> {
    let ten = ten_tim_kiem(info);
    if ten.is_empty() {
        return Vec::new();
    }
    let kq = tra_het(c, &ten, cancel).await;
    if info.tags.is_empty() {
        let mut u: Vec<String> = Vec::new();
        for t in kq.iter().flatten().flat_map(|x| x.tag.iter()) {
            if !u.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                u.push(t.clone());
            }
        }
        u.truncate(15);
        info.tags = u;
    }
    if info.mo_ta.is_empty()
        && let Some(m) = kq
            .iter()
            .flatten()
            .map(|x| &x.mo_ta)
            .find(|t| !t.is_empty())
    {
        info.mo_ta = m.chars().take(1500).collect();
    } else {
        info.mo_ta = info.mo_ta.chars().take(1500).collect();
    }
    NGUON
        .iter()
        .zip(&kq)
        .map(|(s, k)| ExternalRating {
            source: s.ten.to_string(),
            score: k.as_ref().and_then(|x| x.diem),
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
    fn doc_item_per_source() {
        let q = vec!["Solo Leveling".to_string()];
        let ani: Value = serde_json::from_str(r#"{"title":{"romaji":"Ore dake Level Up na Ken","english":"Solo Leveling"},"synonyms":["Only I Level Up"],"averageScore":86,"genres":["Action"],"tags":[{"name":"Dungeon"}],"description":"A<br>story ~!spoiler!~","siteUrl":"https://anilist.co/manga/1"}"#).unwrap();
        let n = doc_item(&NGUON[1], &ani, &q).unwrap();
        assert_eq!(diem_chuoi(n.diem), "8.6/10");
        assert_eq!(n.tag, vec!["Action", "Dungeon"]);
        assert_eq!(n.mo_ta, "A story spoiler");
        let mal: Value = serde_json::from_str(r#"{"title":"Solo Leveling","titles":[{"type":"Default","title":"Solo Leveling"}],"score":null,"genres":[{"name":"Action"}],"url":"https://myanimelist.net/manga/2"}"#).unwrap();
        assert_eq!(
            diem_chuoi(doc_item(&NGUON[0], &mal, &q).unwrap().diem),
            "-/10"
        );
        assert!(doc_item(&NGUON[0], &mal, &["Solo Leveling Ragnarok".to_string()]).is_none());
        let kit: Value = serde_json::from_str(r#"{"attributes":{"canonicalTitle":"Solo Leveling","averageRating":"85.0","slug":"solo-leveling"}}"#).unwrap();
        let k = doc_item(&NGUON[2], &kit, &q).unwrap();
        assert_eq!(
            (diem_chuoi(k.diem), k.url),
            (
                "8.5/10".to_string(),
                "https://kitsu.io/manga/solo-leveling".to_string()
            )
        );
        let mu: Value = serde_json::from_str(r#"{"record":{"title":"Solo Leveling","bayesian_rating":8.4,"genres":[{"genre":"Action"}]},"hit_title":"Solo Leveling"}"#).unwrap();
        assert_eq!(
            diem_chuoi(doc_item(&NGUON[3], &mu, &q).unwrap().diem),
            "8.4/10"
        );
    }
}
