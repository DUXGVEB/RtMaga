#![expect(
    clippy::many_single_char_names,
    clippy::double_ended_iterator_last,
    clippy::as_conversions,
    clippy::fn_params_excessive_bools,
    clippy::unwrap_used,
    reason = "url_manga port preserving main.rs structure"
)]

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::Client;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use url::Url;

use crate::http::CancellationToken;
use crate::url_manga::{
    CHAP, LUI, TIEP, TOI_THIEU, TRANG, UrlMangaError, WebViewBridge, chon, dinh_dang, doc_cache,
    ghi_cache, goc_ten, gop, kiem_tra_chan, kiem_tra_url, lay_byte, lop_html, lop_lienket, lop_raw,
    lop_web, rac, sach, tai_html, tai_luu,
};

#[derive(Default, Debug, Clone)]
pub struct Meta {
    pub tieu_de: String,
    pub chap: Option<f64>,
    pub truoc: Option<String>,
    pub sau: Option<String>,
    pub bia: Vec<String>,
    pub truyen: Option<String>,
    pub ten: Vec<String>,
    pub ten_khac: Vec<String>,
    pub tag: Vec<String>,
    pub mo_ta: String,
}

impl Meta {
    pub fn bo_sung(&mut self, o: Meta) {
        if self.tieu_de.is_empty() {
            self.tieu_de = o.tieu_de;
        }
        self.chap = self.chap.or(o.chap);
        self.truoc = self.truoc.take().or(o.truoc);
        self.sau = self.sau.take().or(o.sau);
        self.bia.extend(o.bia);
        self.truyen = self.truyen.take().or(o.truyen);
        self.ten.extend(o.ten);
        self.ten_khac.extend(o.ten_khac);
        if self.tag.is_empty() {
            self.tag = o.tag;
        }
        if self.mo_ta.is_empty() {
            self.mo_ta = o.mo_ta;
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChuongTimDuoc {
    pub url: String,
    pub ten: String,
    pub so: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct ThongTinTruyen {
    pub url: String,
    pub tieu_de: String,
    pub tags: Vec<String>,
    /// Series description scraped from the page (may be empty).
    pub mo_ta: String,
    /// Candidate series names (display name first), used for external lookups.
    pub ten: Vec<String>,
    /// Alternative titles found on the page.
    pub ten_khac: Vec<String>,
    pub bia: Option<(Vec<u8>, &'static str)>,
    pub bia_url: Option<String>,
    pub chuong: Vec<ChuongTimDuoc>,
    pub start_chapter_url: Option<String>,
}

fn re_chap() -> &'static (Regex, Regex) {
    static R: OnceLock<(Regex, Regex)> = OnceLock::new();
    R.get_or_init(|| {
        (
            Regex::new(r"(?i)(?:\b(?:chapter|chap|chương|chuong|episode|tập|tap|capítulo|capitulo|chapitre|kapitel|глава|ch|ep)|第|#)[\s._:#-]*(\d+(?:[.,_-]\d{1,2})?)(?:\b|_)").unwrap(),
            Regex::new(r"(\d+(?:\.\d+)?)\s*[話话章回화]").unwrap(),
        )
    })
}

pub fn khop_chap(s: &str) -> Option<(usize, usize, f64)> {
    let (a, b) = re_chap();
    let g = a.captures(s).or_else(|| b.captures(s))?.get(1)?;
    Some((
        g.start(),
        g.end(),
        g.as_str().replace([',', '_', '-'], ".").parse().ok()?,
    ))
}

pub fn so_chap(s: &str) -> Option<f64> {
    khop_chap(s).map(|x| x.2)
}

pub fn van_ban(d: &Html, s: &str) -> String {
    d.select(&Selector::parse(s).unwrap())
        .next()
        .map(|e| e.text().collect::<String>().trim().to_string())
        .unwrap_or_default()
}

pub fn tieu_de(d: &Html) -> String {
    let og = Selector::parse(r#"meta[property="og:title"]"#).unwrap();
    d.select(&og)
        .next()
        .and_then(|e| e.value().attr("content"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| van_ban(d, "title"))
}

pub fn chap_noi_dung(d: &Html) -> Option<f64> {
    [
        van_ban(d, "option[selected]"),
        van_ban(d, "h1"),
        tieu_de(d),
        van_ban(d, "title"),
    ]
    .iter()
    .find_map(|s| so_chap(s))
}

pub fn tu_option(d: &Html, goc: &Url) -> Vec<(f64, String)> {
    d.select(&Selector::parse("option[value]").unwrap())
        .filter_map(|e| {
            let v = e.value().attr("value")?.trim();
            if !(v.starts_with("http")
                || v.contains('/')
                || v.contains(".htm")
                || v.contains(".php"))
            {
                return None;
            }
            Some((so_chap(&e.text().collect::<String>())?, gop(goc, v)?))
        })
        .collect()
}

pub fn chon_option(o: &[(f64, String)], hien: Option<f64>, tiep: bool) -> Option<String> {
    let h = hien?;
    if o.len() < 3 {
        return None;
    }
    let it = o.iter().filter(|x| if tiep { x.0 > h } else { x.0 < h });
    let kq = if tiep {
        it.min_by(|a, b| a.0.total_cmp(&b.0))
    } else {
        it.max_by(|a, b| a.0.total_cmp(&b.0))
    };
    kq.map(|x| x.1.clone())
}

pub fn chon_nut(d: &Html, goc: &Url, tiep: bool, hien: Option<f64>) -> Option<(i32, String)> {
    let (tu, doi, rel) = if tiep {
        (TIEP, LUI, "next")
    } else {
        (LUI, TIEP, "prev")
    };
    let sel = Selector::parse("a[href], link[rel][href], [data-href], [data-url]").unwrap();
    let img = Selector::parse("img").unwrap();
    let mut tot: Option<(i32, String)> = None;
    for e in d.select(&sel) {
        let v = e.value();
        let Some(u) = v
            .attr("href")
            .or(v.attr("data-href"))
            .or(v.attr("data-url"))
            .and_then(|u| gop(goc, u))
        else {
            continue;
        };
        let Ok(p) = Url::parse(&u) else { continue };
        if goc_ten(&p) != goc_ten(goc) || (p.path() == goc.path() && p.query() == goc.query()) {
            continue;
        }
        let chu = e
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let alt = e
            .select(&img)
            .filter_map(|i| i.value().attr("alt"))
            .collect::<Vec<_>>()
            .join(" ");
        let hien_thi = format!(
            "{} {} {} {}",
            if chu.chars().count() <= 60 {
                chu.as_str()
            } else {
                ""
            },
            v.attr("title").unwrap_or(""),
            v.attr("aria-label").unwrap_or(""),
            alt
        )
        .to_lowercase();
        let r = v.attr("rel").unwrap_or("").to_lowercase();
        let n = format!(
            "{} {} {} {}",
            hien_thi,
            v.attr("class").unwrap_or(""),
            v.attr("id").unwrap_or(""),
            r
        )
        .to_lowercase();
        if !tu.iter().any(|k| n.contains(k)) || doi.iter().any(|k| n.contains(k)) {
            continue;
        }
        let ch = CHAP.iter().any(|k| n.contains(k));
        if !ch && TRANG.iter().any(|k| hien_thi.contains(k)) {
            continue;
        }
        let m = so_chap(&n).or_else(|| so_chap(&percent_decode_str(p.path()).decode_utf8_lossy()));
        if let (Some(a), Some(b)) = (hien, m)
            && ((tiep && b <= a) || (!tiep && b >= a))
        {
            continue;
        }
        let chung = goc
            .path_segments()
            .into_iter()
            .flatten()
            .zip(p.path_segments().into_iter().flatten())
            .take_while(|(a, b)| a == b)
            .count()
            .min(3);
        let s = 1
            + 10 * i32::from(r.contains(rel))
            + 4 * i32::from(ch)
            + i32::try_from(chung).unwrap_or(0);
        if tot.as_ref().is_none_or(|t| s > t.0) {
            tot = Some((s, u));
        }
    }
    tot
}

pub fn anh_dai_dien(d: &Html, goc: &Url) -> Vec<String> {
    let sel = Selector::parse(r#"meta[property="og:image"], meta[property="og:image:secure_url"], meta[name="twitter:image"], meta[name="twitter:image:src"], meta[itemprop="image"], link[rel="image_src"]"#).unwrap();
    let mut out: Vec<String> = d
        .select(&sel)
        .filter_map(|e| gop(goc, e.value().attr("content").or(e.value().attr("href"))?))
        .filter(|u| !rac(u, true))
        .collect();
    if out.is_empty() {
        let img_sel = Selector::parse(
            r#"img[class*="cover" i], img[id*="cover" i], img[class*="poster" i], img[class*="thumb" i], img[itemprop="image"]"#,
        )
        .unwrap();
        for e in d.select(&img_sel) {
            let v = e.value();
            if let Some(raw) = v
                .attr("data-src")
                .or(v.attr("data-original"))
                .or(v.attr("src"))
                && let Some(u) = gop(goc, raw)
                && !rac(&u, true)
                && !out.contains(&u)
            {
                out.push(u);
            }
        }
    }
    out
}

pub fn url_truyen(d: &Html, goc: &Url) -> Option<String> {
    let ok = |u: &String| {
        Url::parse(u).is_ok_and(|p| {
            goc_ten(&p) == goc_ten(goc) && p.path() != goc.path() && p.path().len() > 1
        })
    };
    let re = Regex::new(r#""(?:item|@id)"\s*:\s*"(https?:[^"]+)""#).unwrap();
    let ld = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    let a: Vec<String> = d
        .select(&ld)
        .map(|e| e.text().collect::<String>())
        .filter(|t| t.contains("BreadcrumbList"))
        .flat_map(|t| {
            re.captures_iter(&t)
                .map(|c| sach(&c[1]))
                .collect::<Vec<_>>()
        })
        .filter(|u| ok(u))
        .collect();
    let br = Selector::parse(r#"[class*="breadcrumb" i] a[href], [id*="breadcrumb" i] a[href]"#)
        .unwrap();
    a.last().cloned().or_else(|| {
        d.select(&br)
            .filter_map(|e| gop(goc, e.value().attr("href")?))
            .filter(|u| ok(u))
            .last()
    })
}

/// Full page metadata: navigation plus names, alt names, tags, description.
pub fn thong_tin(h: &str, goc: &Url) -> Meta {
    let mut m = thong_tin_nav(h, goc);
    let d = Html::parse_document(h);
    m.ten = ung_vien_ten(&d);
    m.ten_khac = ten_khac(&d);
    m.tag = {
        let t = tag_html(&d, goc);
        if t.is_empty() {
            trich_tag(&d, &ten_truyen(&d, goc), goc.host_str().unwrap_or(""))
        } else {
            t
        }
    };
    m.mo_ta = mo_ta_html(&d);
    m
}

/// Cheap navigation-only metadata (chapter number, prev/next, cover, series link).
pub fn thong_tin_nav(h: &str, goc: &Url) -> Meta {
    let d = Html::parse_document(h);
    let chap =
        chap_noi_dung(&d).or_else(|| so_chap(&percent_decode_str(goc.path()).decode_utf8_lossy()));
    let o = tu_option(&d, goc);
    let nut = |tiep: bool| match chon_nut(&d, goc, tiep, chap) {
        Some((s, u)) if s >= 5 => Some(u),
        y => chon_option(&o, chap, tiep).or(y.map(|x| x.1)),
    };
    Meta {
        tieu_de: tieu_de(&d),
        chap,
        truoc: nut(false),
        sau: nut(true),
        bia: anh_dai_dien(&d, goc),
        truyen: url_truyen(&d, goc),
        ..Meta::default()
    }
}

pub async fn lan_can(
    c: &Client,
    goc: &Url,
    tiep: bool,
    cancel: &CancellationToken,
) -> Option<String> {
    let p = percent_decode_str(goc.path())
        .decode_utf8_lossy()
        .into_owned();
    let (a, b, _) = khop_chap(&p)?;
    let so: u64 = p[a..b].parse().ok()?;
    let moi = if tiep { so + 1 } else { so.checked_sub(1)? };
    let mut u = goc.clone();
    u.set_path(&format!("{}{:0w$}{}", &p[..a], moi, &p[b..], w = b - a));
    let t = tai_html(c, u.as_str(), goc.as_str(), cancel).await.ok()?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "chapter number comparison mirrors main.rs f64"
    )]
    let moi_f64 = moi as f64;
    (chap_noi_dung(&Html::parse_document(&t)) == Some(moi_f64)).then(|| u.to_string())
}

pub async fn tai_bia(
    c: &Client,
    u: &str,
    rf: &str,
    trang: &[String],
    cancel: &CancellationToken,
) -> Option<(Vec<u8>, &'static str)> {
    let p = Url::parse(u).ok()?;
    if trang
        .iter()
        .any(|t| Url::parse(t).is_ok_and(|x| x.path() == p.path()))
    {
        return None;
    }
    let b = lay_byte(c, u, rf, cancel).await?;
    let e = dinh_dang(&b)?;
    imagesize::blob_size(&b)
        .map_or(true, |s| s.width >= 100 && s.height >= 100)
        .then_some((b, e))
}

fn clean_series_title(raw: &str) -> String {
    let mut s = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    for sep in [" | ", " - ", " — ", " :: "] {
        if let Some((head, _)) = s.split_once(sep) {
            let h = head.trim();
            if h.chars().count() >= 2 {
                s = h.to_owned();
                break;
            }
        }
    }
    s.trim().to_owned()
}

pub fn ten_truyen(d: &Html, goc: &Url) -> String {
    let ld_sel = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    for el in d.select(&ld_sel) {
        let raw = el.text().collect::<String>();
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            for item in json_ld_items(&val) {
                let ty = item.get("@type").and_then(Value::as_str).unwrap_or("");
                if matches!(
                    ty,
                    "Book" | "ComicSeries" | "CreativeWorkSeries" | "Article" | "WebPage"
                ) && let Some(name) = item.get("name").and_then(Value::as_str)
                {
                    let c = clean_series_title(name);
                    if !c.is_empty() {
                        return c;
                    }
                }
            }
        }
    }
    let h1 = clean_series_title(&van_ban(d, "h1"));
    if !h1.is_empty() {
        return h1;
    }
    let td = clean_series_title(&tieu_de(d));
    if !td.is_empty() {
        return td;
    }
    goc.host_str().unwrap_or("Manga").to_owned()
}

fn json_ld_items(val: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    match val {
        Value::Object(map) => {
            out.push(val);
            if let Some(graph) = map.get("@graph").and_then(Value::as_array) {
                for item in graph {
                    out.push(item);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr {
                out.push(item);
            }
        }
        _ => {}
    }
    out
}

fn is_noise_tag(tag: &str, title: &str, host: &str) -> bool {
    let low = tag.to_lowercase();
    if tag.chars().count() < 2 || tag.chars().count() > 40 {
        return true;
    }
    if tag.chars().all(|c| c.is_ascii_digit() || c.is_whitespace()) {
        return true;
    }
    if so_chap(tag).is_some() {
        return true;
    }
    if low.starts_with("http://") || low.starts_with("https://") {
        return true;
    }
    if !title.is_empty() && low == title.to_lowercase() {
        return true;
    }
    if !host.is_empty() && low.contains(&host.to_lowercase()) {
        return true;
    }
    [
        "home",
        "manga",
        "comic",
        "read online",
        "trang chủ",
        "đọc truyện",
        "thể loại",
        "danh sách",
        "tất cả",
        "首页",
        "全部",
        "分类",
        "漫画",
        "ホーム",
        "すべて",
        "一覧",
        "ジャンル",
        "タグ",
    ]
    .contains(&low.as_str())
}

fn normalize_tag_candidate(raw: &str) -> String {
    let mut s = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_start_matches('#')
        .trim()
        .to_owned();
    if let Some(idx) = s.rfind(['(', '[']) {
        let tail = s[idx..].trim();
        if tail.chars().any(|c| c.is_ascii_digit()) {
            s = s[..idx].trim().to_owned();
        }
    }
    s
}

fn is_chrome_ancestor(el: ElementRef<'_>) -> bool {
    let mut cur = el.parent();
    while let Some(node) = cur {
        if let Some(elem) = ElementRef::wrap(node)
            && matches!(elem.value().name(), "header" | "nav" | "footer")
        {
            return true;
        }
        cur = node.parent();
    }
    false
}

pub fn trich_tag(d: &Html, tieu_de_truyen: &str, host: &str) -> Vec<String> {
    let mut raw_tags = Vec::new();
    let ld_sel = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    for el in d.select(&ld_sel) {
        if let Ok(val) = serde_json::from_str::<Value>(&el.text().collect::<String>()) {
            for item in json_ld_items(&val) {
                for key in ["genre", "keywords", "about"] {
                    match item.get(key) {
                        Some(Value::String(s)) => {
                            raw_tags.extend(s.split([',', '、', ';']).map(str::to_owned));
                        }
                        Some(Value::Array(arr)) => {
                            for v in arr {
                                if let Some(s) = v.as_str() {
                                    raw_tags.push(s.to_owned());
                                } else if let Some(s) = v.get("name").and_then(Value::as_str) {
                                    raw_tags.push(s.to_owned());
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    let meta_sel =
        Selector::parse(r#"meta[name="keywords" i], meta[property="article:tag" i]"#).unwrap();
    for el in d.select(&meta_sel) {
        if let Some(content) = el.value().attr("content") {
            raw_tags.extend(content.split([',', '、', ';']).map(str::to_owned));
        }
    }
    let tag_sel = Selector::parse(
        r#"a[rel~="tag" i], [class*="genre" i] a, [id*="genre" i] a, [class*="tag" i] a, [id*="tag" i] a, [class*="category" i] a, [id*="category" i] a, a[class*="genre" i], a[class*="tag" i], a[class*="category" i]"#,
    )
    .unwrap();
    for el in d.select(&tag_sel) {
        if is_chrome_ancestor(el) {
            continue;
        }
        raw_tags.push(el.text().collect::<String>());
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in raw_tags {
        let norm = normalize_tag_candidate(&raw);
        if is_noise_tag(&norm, tieu_de_truyen, host) {
            continue;
        }
        if seen.insert(norm.to_lowercase()) {
            out.push(norm);
            if out.len() >= 24 {
                break;
            }
        }
    }
    out
}

fn mau_url_chuong(u: &Url, fallback_num: Option<f64>) -> String {
    let path = percent_decode_str(u.path()).decode_utf8_lossy();
    let templated = if let Some((a, b, _)) = khop_chap(&path) {
        format!("{}{{n}}{}", &path[..a], &path[b..])
    } else if fallback_num.is_some() {
        Regex::new(r"\d+(?:[.,_-]\d{1,2})?")
            .unwrap()
            .replace_all(&path, "{n}")
            .into_owned()
    } else {
        path.into_owned()
    };
    format!("{}{}", u.host_str().unwrap_or(""), templated)
}

pub fn danh_sach_chuong(d: &Html, goc: &Url) -> Vec<ChuongTimDuoc> {
    let sel = Selector::parse("a[href]").unwrap();
    let mut groups: BTreeMap<String, Vec<(bool, ChuongTimDuoc)>> = BTreeMap::new();
    for e in d.select(&sel) {
        let Some(href) = e.value().attr("href") else {
            continue;
        };
        let Some(u_str) = gop(goc, href) else {
            continue;
        };
        let Ok(u) = Url::parse(&u_str) else {
            continue;
        };
        if goc_ten(&u) != goc_ten(goc) || (u.path() == goc.path() && u.query() == goc.query()) {
            continue;
        }
        let text = e
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let decoded_path = percent_decode_str(u.path()).decode_utf8_lossy();
        let num = so_chap(&text)
            .or_else(|| so_chap(&decoded_path))
            .or_else(|| u.query().and_then(so_chap));
        let Some(n) = num else {
            continue;
        };
        let key = mau_url_chuong(&u, Some(n));
        let ten = if text.is_empty() {
            format!("Chapter {n}")
        } else {
            text
        };
        groups.entry(key).or_default().push((
            !is_chrome_ancestor(e),
            ChuongTimDuoc {
                url: u_str,
                ten,
                so: Some(n),
            },
        ));
    }

    let mut best_anchors: Vec<ChuongTimDuoc> = groups
        .into_values()
        .map(|items| {
            let mut seen = HashSet::new();
            let mut non_chrome = 0_usize;
            let mut list = Vec::new();
            for (ok_area, item) in items {
                let norm = item.url.trim_end_matches('/').to_owned();
                if seen.insert(norm) {
                    if ok_area {
                        non_chrome += 1;
                    }
                    list.push(item);
                }
            }
            (non_chrome, list)
        })
        .max_by_key(|(non_chrome, list)| (*non_chrome, list.len()))
        .map(|(_, list)| list)
        .unwrap_or_default();

    let opt_list: Vec<ChuongTimDuoc> = {
        let mut seen = HashSet::new();
        tu_option(d, goc)
            .into_iter()
            .filter_map(|(n, u)| {
                seen.insert(u.trim_end_matches('/').to_owned())
                    .then(|| ChuongTimDuoc {
                        url: u,
                        ten: format!("Chapter {n}"),
                        so: Some(n),
                    })
            })
            .collect()
    };

    if opt_list.len() > best_anchors.len() {
        best_anchors = opt_list;
    }
    best_anchors.sort_by(|a, b| match (a.so, b.so) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => std::cmp::Ordering::Equal,
    });
    best_anchors
}

pub async fn duyet_chuoi_chuong(
    c: &Client,
    start_url: &Url,
    start_html: &str,
    cancel: &CancellationToken,
) -> Vec<ChuongTimDuoc> {
    let mut visited = HashSet::new();
    visited.insert(start_url.as_str().trim_end_matches('/').to_owned());
    let start_meta = thong_tin_nav(start_html, start_url);
    let start_item = ChuongTimDuoc {
        url: start_url.to_string(),
        ten: start_meta
            .chap
            .map_or_else(|| start_meta.tieu_de.clone(), |n| format!("Chapter {n}")),
        so: start_meta.chap,
    };

    let mut backward = Vec::new();
    let mut cur_url = start_meta.truoc;
    let mut hops = 0_usize;
    while let Some(u_str) = cur_url.take() {
        if cancel.is_cancelled() || hops >= 500 {
            break;
        }
        let norm = u_str.trim_end_matches('/').to_owned();
        if !visited.insert(norm) {
            break;
        }
        hops += 1;
        let Ok(u) = Url::parse(&u_str) else { break };
        let Ok(h) = tai_html(c, u.as_str(), start_url.as_str(), cancel).await else {
            break;
        };
        let mut m = thong_tin_nav(&h, &u);
        if m.truoc.is_none() {
            m.truoc = lan_can(c, &u, false, cancel).await;
        }
        backward.push(ChuongTimDuoc {
            url: u_str,
            ten: m
                .chap
                .map_or_else(|| m.tieu_de.clone(), |n| format!("Chapter {n}")),
            so: m.chap,
        });
        cur_url = m.truoc;
    }
    backward.reverse();

    let mut forward = Vec::new();
    let mut cur_url = start_meta.sau;
    let mut hops = 0_usize;
    while let Some(u_str) = cur_url.take() {
        if cancel.is_cancelled() || hops >= 500 {
            break;
        }
        let norm = u_str.trim_end_matches('/').to_owned();
        if !visited.insert(norm) {
            break;
        }
        hops += 1;
        let Ok(u) = Url::parse(&u_str) else { break };
        let Ok(h) = tai_html(c, u.as_str(), start_url.as_str(), cancel).await else {
            break;
        };
        let mut m = thong_tin_nav(&h, &u);
        if m.sau.is_none() {
            m.sau = lan_can(c, &u, true, cancel).await;
        }
        forward.push(ChuongTimDuoc {
            url: u_str,
            ten: m
                .chap
                .map_or_else(|| m.tieu_de.clone(), |n| format!("Chapter {n}")),
            so: m.chap,
        });
        cur_url = m.sau;
    }

    let mut all = backward;
    all.push(start_item);
    all.extend(forward);
    all
}

/// Light chapter-page check. A group of at least `TOI_THIEU` same-folder
/// images counts only when two sampled images (first, middle) decode as real
/// pages (>= 300x300). Nothing is stored: this runs on import and on update.
async fn trang_chuong(
    c: &Client,
    html: &str,
    goc: &Url,
    cancel: &CancellationToken,
) -> Option<Vec<String>> {
    let hien = {
        let d = Html::parse_document(html);
        chap_noi_dung(&d)
            .or_else(|| so_chap(&percent_decode_str(goc.path()).decode_utf8_lossy()))
    };
    for k in 0..3_usize {
        let raw = match k {
            0 => lop_html(html, goc),
            1 => lop_raw(html, goc),
            _ => lop_lienket(c, html, goc, cancel).await,
        };
        if let Some(g) = nhom_anh_hop_le(c, chon(raw, hien, false), goc.as_str(), cancel).await {
            return Some(g);
        }
    }
    None
}

async fn nhom_anh_hop_le(
    c: &Client,
    groups: Vec<Vec<String>>,
    rf: &str,
    cancel: &CancellationToken,
) -> Option<Vec<String>> {
    for g in groups {
        if g.len() < TOI_THIEU {
            continue;
        }
        let mut ok = true;
        for u in [&g[0], &g[g.len() / 2]] {
            if cancel.is_cancelled() {
                return None;
            }
            let page = match lay_byte(c, u, rf, cancel).await {
                Some(b) if dinh_dang(&b).is_some() => {
                    imagesize::blob_size(&b).is_ok_and(|s| s.width >= 300 && s.height >= 300)
                }
                _ => false,
            };
            if !page {
                ok = false;
                break;
            }
        }
        if ok {
            return Some(g);
        }
    }
    None
}

/// Lightweight series lookup: title, cover, tags, description and the chapter
/// list. Never stores chapter pages; those are fetched lazily per chapter by
/// the app layer (see `download::tai_mot_chuong`).
#[expect(clippy::too_many_lines, reason = "mirrors main.rs flow; split would obscure it")]
pub async fn lay_thong_tin_truyen(
    c: &Client,
    raw_url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    allow_local: bool,
) -> Result<ThongTinTruyen, UrlMangaError> {
    let mut goc =
        Url::parse(raw_url.trim()).map_err(|e| UrlMangaError::InvalidUrl(e.to_string()))?;
    goc.set_fragment(None);
    kiem_tra_url(&goc, allow_local)?;

    let mut active_html = tai_html(c, goc.as_str(), goc.as_str(), cancel).await?;
    let mut trang = trang_chuong(c, &active_html, &goc, cancel).await;
    let mut la_chuong = trang.is_some();
    if !la_chuong
        && danh_sach_chuong(&Html::parse_document(&active_html), &goc).is_empty()
        && let Some(xem) = web_xem_truoc(goc.as_str(), web, cancel).await?
    {
        if !xem.dom.is_empty() {
            if let Some(gate) = kiem_tra_chan(&xem.dom, &goc) {
                return Err(gate);
            }
            active_html = xem.dom;
        }
        la_chuong = xem.la_chuong;
        trang = Some(xem.trang);
    }
    let trang = trang.unwrap_or_default();
    let host = goc.host_str().unwrap_or("").to_owned();

    if la_chuong {
        let (series_url_opt, mut title, mut tags, mut bia_cands, mut mo_ta, mut ten, mut ten_kh) = {
            let doc = Html::parse_document(&active_html);
            let t = ten_truyen(&doc, &goc);
            let m = thong_tin(&active_html, &goc);
            let tg = if m.tag.is_empty() {
                trich_tag(&doc, &t, &host)
            } else {
                m.tag.clone()
            };
            (
                url_truyen(&doc, &goc),
                t,
                tg,
                anh_dai_dien(&doc, &goc),
                m.mo_ta,
                m.ten,
                m.ten_khac,
            )
        };
        let mut series_url = goc.to_string();
        let mut chuong = Vec::new();

        if let Some(ref su) = series_url_opt
            && let Ok(su_parsed) = Url::parse(su)
            && let Ok(su_html) = tai_html(c, su, goc.as_str(), cancel).await
        {
            let su_doc = Html::parse_document(&su_html);
            series_url = su.clone();
            title = ten_truyen(&su_doc, &su_parsed);
            let sm = thong_tin(&su_html, &su_parsed);
            tags = if sm.tag.is_empty() {
                trich_tag(&su_doc, &title, &host)
            } else {
                sm.tag.clone()
            };
            if !sm.mo_ta.is_empty() {
                mo_ta = sm.mo_ta;
            }
            if !sm.ten.is_empty() {
                ten = sm.ten;
            }
            ten_kh.extend(sm.ten_khac);
            let mut su_bia = anh_dai_dien(&su_doc, &su_parsed);
            su_bia.extend(bia_cands);
            bia_cands = su_bia;
            chuong = danh_sach_chuong(&su_doc, &su_parsed);
        }
        if chuong.len() < 2 {
            let walked = duyet_chuoi_chuong(c, &goc, &active_html, cancel).await;
            if walked.len() > chuong.len() {
                chuong = walked;
            }
        }
        let bia = download_first_cover(c, &bia_cands, &series_url, &trang, cancel).await;
        return Ok(ThongTinTruyen {
            url: series_url,
            tieu_de: title,
            tags,
            mo_ta,
            ten,
            ten_khac: ten_kh,
            bia: bia.as_ref().map(|(_, b)| b.clone()),
            bia_url: bia.map(|(u, _)| u),
            chuong,
            start_chapter_url: Some(goc.to_string()),
        });
    }

    let (title, tags, bia_cands, chuong, mo_ta, ten, ten_kh) = {
        let doc = Html::parse_document(&active_html);
        let t = ten_truyen(&doc, &goc);
        let m = thong_tin(&active_html, &goc);
        let tg = if m.tag.is_empty() {
            trich_tag(&doc, &t, &host)
        } else {
            m.tag.clone()
        };
        (
            t,
            tg,
            anh_dai_dien(&doc, &goc),
            danh_sach_chuong(&doc, &goc),
            m.mo_ta,
            m.ten,
            m.ten_khac,
        )
    };
    if chuong.is_empty() {
        return Err(UrlMangaError::NoChapters(goc.to_string()));
    }
    let bia = download_first_cover(c, &bia_cands, goc.as_str(), &[], cancel).await;
    Ok(ThongTinTruyen {
        url: goc.to_string(),
        tieu_de: title,
        tags,
        mo_ta,
        ten,
        ten_khac: ten_kh,
        bia: bia.as_ref().map(|(_, b)| b.clone()),
        bia_url: bia.map(|(u, _)| u),
        chuong,
        start_chapter_url: None,
    })
}

async fn download_first_cover(
    c: &Client,
    cands: &[String],
    rf: &str,
    trang: &[String],
    cancel: &CancellationToken,
) -> Option<(String, (Vec<u8>, &'static str))> {
    for u in cands {
        if cancel.is_cancelled() {
            return None;
        }
        if let Some(b) = tai_bia(c, u, rf, trang, cancel).await {
            return Some((u.clone(), b));
        }
    }
    None
}
fn cat_ten(s: &str) -> String {
    s.trim_matches(|c: char| c.is_whitespace() || "-|–—:·•»«".contains(c))
        .to_string()
}

/// Strip chapter markers, site suffixes and boilerplate prefixes from a title.
/// Returns candidates, most specific first.
pub fn lam_sach_ten(s: &str) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let c = match re_chap().0.find(s) {
        Some(m) if !cat_ten(&s[..m.start()]).is_empty() => cat_ten(&s[..m.start()]),
        Some(m) => cat_ten(&s[m.end()..]),
        None => cat_ten(s),
    };
    let a = cat_ten(
        c.split(" | ")
            .next()
            .unwrap_or("")
            .split(" – ")
            .next()
            .unwrap_or("")
            .split(" — ")
            .next()
            .unwrap_or(""),
    );
    let b = cat_ten(a.split(" - ").next().unwrap_or(""));
    let r = R.get_or_init(|| {
        Regex::new(r"(?i)^(?:đọc truyện tranh|đọc truyện|doc truyen tranh|doc truyen|truyện tranh|read|manga)\s+|\s+(?:online|raw|manga)$").unwrap()
    });
    [b, a]
        .into_iter()
        .map(|x| cat_ten(&r.replace_all(&x, "")))
        .filter(|x| x.chars().count() >= 2)
        .collect()
}

/// Candidate series names from `h1`, `og:title` and `title`, deduplicated.
pub fn ung_vien_ten(d: &Html) -> Vec<String> {
    let og = d
        .select(&Selector::parse(r#"meta[property="og:title"]"#).unwrap())
        .next()
        .and_then(|e| e.value().attr("content"))
        .unwrap_or("")
        .to_string();
    let mut kq: Vec<String> = Vec::new();
    for t in [van_ban(d, "h1"), og, van_ban(d, "title")]
        .iter()
        .flat_map(|s| lam_sach_ten(s))
    {
        if !kq.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
            kq.push(t);
        }
    }
    kq
}

/// Alternative titles ("Tên khác", "Other names", "別名", ...).
pub fn ten_khac(d: &Html) -> Vec<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    let re = R.get_or_init(|| {
        Regex::new(r"(?i)^\s*(?:tên khác|ten khac|tên gọi khác|other names?|alternative(?: titles?| names?)?|also known as|別名|別称|别名|又名|다른 이름)\s*[:：]?\s*").unwrap()
    });
    let sel = Selector::parse("li, p, div, span, td, dd, tr").unwrap();
    let gon = |e: ElementRef<'_>| {
        e.text()
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut kq: Vec<String> = Vec::new();
    for e in d.select(&sel) {
        let t = gon(e);
        let Some(m) = re.find(&t) else { continue };
        let mut r = t[m.end()..].to_string();
        if r.is_empty() {
            r = e
                .next_siblings()
                .find_map(ElementRef::wrap)
                .map(gon)
                .unwrap_or_default();
        }
        if r.chars().count() > 120 {
            continue;
        }
        for x in r
            .split(|c: char| ";,/|·、，；".contains(c))
            .map(|x| x.trim().to_string())
            .filter(|x| x.chars().count() >= 2)
        {
            if !kq.iter().any(|y| y.to_lowercase() == x.to_lowercase()) {
                kq.push(x);
            }
        }
    }
    kq.truncate(6);
    kq
}

fn menu(e: &ElementRef<'_>) -> bool {
    let v = e.value();
    matches!(v.name(), "nav" | "header" | "footer" | "aside")
        || ["class", "id"].iter().any(|k| {
            v.attr(k).is_some_and(|s| {
                let s = s.to_lowercase();
                [
                    "menu",
                    "nav",
                    "sidebar",
                    "footer",
                    "widget",
                    "dropdown",
                    "breadcrumb",
                ]
                .iter()
                .any(|w| s.contains(w))
            })
        })
}

/// Genre/tag labels: JSON-LD `genre` first, else the first group of
/// genre/tag/category links outside menus.
pub fn tag_html(d: &Html, goc: &Url) -> Vec<String> {
    let ld = Selector::parse(r#"script[type="application/ld+json"]"#).unwrap();
    let ld_genre = Regex::new(r#""genre"\s*:\s*(\[[^\]]*\]|"[^"]*")"#).unwrap();
    let chuoi = Regex::new(r#""([^"]+)""#).unwrap();
    for e in d.select(&ld) {
        let t = e.text().collect::<String>();
        if let Some(c) = ld_genre.captures(&t) {
            let v: Vec<String> = chuoi
                .captures_iter(&c[1])
                .map(|x| x[1].to_string())
                .collect();
            if !v.is_empty() {
                return v;
            }
        }
    }
    let re = Regex::new(
        r"(?i)[/?&=](?:genres?|the-?loai|tags?|categor(?:y|ies)|danh-?muc|themes?)(?:[/=.]|$)",
    )
    .unwrap();
    let mut nhom: Vec<(String, Vec<String>)> = Vec::new();
    for e in d.select(&Selector::parse("a[href]").unwrap()) {
        let Some(p) = e
            .value()
            .attr("href")
            .and_then(|h| gop(goc, h))
            .and_then(|u| Url::parse(&u).ok())
        else {
            continue;
        };
        if !re.is_match(
            &percent_decode_str(&format!("{}?{}", p.path(), p.query().unwrap_or("")))
                .decode_utf8_lossy(),
        ) || e.ancestors().filter_map(ElementRef::wrap).any(|x| menu(&x))
        {
            continue;
        }
        let t = e.text().collect::<String>().trim().to_string();
        if t.is_empty() || t.chars().count() > 30 {
            continue;
        }
        let id = format!("{:?}", e.parent().map(|x| x.id()));
        match nhom.iter().position(|g| g.0 == id) {
            Some(i) => nhom[i].1.push(t),
            None => nhom.push((id, vec![t])),
        }
    }
    nhom.into_iter().next().map(|g| g.1).unwrap_or_default()
}

/// Series description from summary/synopsis blocks, else meta description.
pub fn mo_ta_html(d: &Html) -> String {
    let gon = |s: String| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let sel = Selector::parse(r#"[class*="summary" i], [class*="synopsis" i], [class*="description" i], [class*="gioi-thieu" i], [class*="tom-tat" i], [id*="summary" i], [id*="synopsis" i], [id*="description" i]"#).unwrap();
    d.select(&sel)
        .map(|e| gon(e.text().collect::<Vec<_>>().join(" ")))
        .find(|t| (40..=2000).contains(&t.chars().count()))
        .or_else(|| {
            let m = Selector::parse(r#"meta[property="og:description"], meta[name="description"]"#)
                .unwrap();
            d.select(&m)
                .filter_map(|e| e.value().attr("content"))
                .map(|t| gon(t.to_string()))
                .find(|t| t.chars().count() >= 40)
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_metadata() {
        assert_eq!(
            lam_sach_ten("Foo Series Chapter 12 - Site")[0],
            "Foo Series"
        );
        assert_eq!(
            lam_sach_ten("Foo Series - Read Online | Site")[0],
            "Foo Series"
        );
        let g = Url::parse("http://a.com/s/foo").unwrap();
        let d = Html::parse_document(
            r#"<html><body><nav><a href="/the-loai/romance">Romance</a></nav><ul><li><label>Tên khác:</label> Fu Series; Foo</li><li><label>Thể loại:</label><a href="/the-loai/action">Hành động</a><a href="/the-loai/fantasy">Giả tưởng</a></li></ul><div class="summary">Một anh hùng trỗi dậy từ những tàn tro của vương quốc cũ, mang theo thanh gươm cuối cùng.</div></body></html>"#,
        );
        assert_eq!(tag_html(&d, &g), vec!["Hành động", "Giả tưởng"]);
        assert_eq!(ten_khac(&d), vec!["Fu Series", "Foo"]);
        assert!(mo_ta_html(&d).starts_with("Một anh hùng"));
        let ld = Html::parse_document(
            r#"<script type="application/ld+json">{"@type":"Book","genre":["Action","Drama"]}</script>"#,
        );
        assert_eq!(tag_html(&ld, &g), vec!["Action", "Drama"]);
    }

    #[test]
    fn chapter_numbers() {
        assert_eq!(so_chap("/img/ch12_001.jpg"), Some(12.0));
        assert_eq!(so_chap("Foo - Chapter 12.5 | Site"), Some(12.5));
        assert_eq!(so_chap("第12話"), Some(12.0));
        assert_eq!(so_chap("/truyen/chuong-7-5.html"), Some(7.5));
    }
}
