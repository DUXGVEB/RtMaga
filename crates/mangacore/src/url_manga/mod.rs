#![expect(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::unwrap_used,
    clippy::fn_params_excessive_bools,
    clippy::manual_is_variant_and,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::needless_raw_string_hashes,
    reason = "url_manga port preserving main.rs structure"
)]

pub mod download;
pub mod meta;
pub mod nguon;

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::Client;
use reqwest::header::{ACCEPT, CONTENT_TYPE, REFERER};
use scraper::{Html, Selector};
use tokio::sync::Semaphore;
use url::Url;

use crate::http::CancellationToken;
use meta::{chap_noi_dung, so_chap};

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
pub const TOI_THIEU: usize = 3;
pub const RAC: &[&str] = &[
    "logo",
    "icon",
    "icons",
    "avatar",
    "avatars",
    "banner",
    "banners",
    "sprite",
    "sprites",
    "favicon",
    "loading",
    "loader",
    "placeholder",
    "blank",
    "spacer",
    "pixel",
    "emoji",
    "emojis",
    "ads",
    "ad",
    "adv",
    "advert",
    "sponsor",
    "gravatar",
    "thumb",
    "thumbs",
    "thumbnail",
    "thumbnails",
    "badge",
    "captcha",
];
pub const TIEP: &[&str] = &[
    "next",
    "sau",
    "tiếp",
    "tiep",
    "→",
    "›",
    "»",
    ">>",
    "▶",
    "▷",
    "次",
    "下一",
    "다음",
    "siguiente",
    "suivant",
    "nächste",
    "следующ",
    "próxim",
    "proxim",
];
pub const LUI: &[&str] = &[
    "prev",
    "trước",
    "truoc",
    "←",
    "‹",
    "«",
    "<<",
    "◀",
    "◁",
    "前",
    "上一",
    "이전",
    "anterior",
    "précédent",
    "precedent",
    "vorherige",
    "предыдущ",
    "vorige",
];
pub const CHAP: &[&str] = &[
    "chap",
    "chương",
    "chuong",
    "chapter",
    "episode",
    "tập",
    "話",
    "话",
    "章",
    "回",
    "화",
    "capítulo",
    "capitulo",
    "chapitre",
    "kapitel",
    "глава",
];
pub const TRANG: &[&str] = &["page", "trang", "ページ", "页", "페이지", "página", "seite"];
pub const CUON: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const u0=location.href;let k=[],d=0,y='';const xong=()=>scrollY+innerHeight>=document.documentElement.scrollHeight-4&&k.every(e=>e.scrollTop+e.clientHeight>=e.scrollHeight-4);for(let i=0;i<500&&d<4&&location.href===u0;i++){if(i%10===0)k=[...document.querySelectorAll('*')].filter(e=>e.scrollHeight>e.clientHeight+200&&/auto|scroll/.test(getComputedStyle(e).overflowY));scrollBy(0,innerHeight*0.9);k.forEach(e=>e.scrollBy(0,e.clientHeight*0.9));await w(250);const s=document.documentElement.scrollHeight+':'+k.map(e=>e.scrollHeight).join();d=xong()&&s===y?d+1:0;y=s}return 'ok'})()"#;
pub const THU: &str = r#"(()=>{const o=[];let n=0;for(const e of document.querySelectorAll('img,canvas')){const c=e.tagName==='CANVAS',w=c?e.width:e.naturalWidth,h=c?e.height:e.naturalHeight;if(w<300||h<300)continue;const u=c?'':(e.currentSrc||e.src);if(!c&&!u)continue;e.dataset.rtx=n;o.push((c||/^(blob|data):/.test(u)?'d':'u')+'\t'+n+'\t'+Math.round(e.getBoundingClientRect().width)+'\t'+(c?'':u.slice(0,2048)));n++}return o.join('\n')})()"#;
pub const LAY: &str = r#"(()=>{const e=document.querySelector('[data-rtx="@N"]');if(e.tagName==='CANVAS')return e.toDataURL('image/png');const c=document.createElement('canvas');c.width=e.naturalWidth;c.height=e.naturalHeight;c.getContext('2d').drawImage(e,0,0);return c.toDataURL('image/png')})()"#;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum UrlMangaError {
    #[error("invalid url: {0}")]
    InvalidUrl(String),
    #[error("login required: {0}")]
    LoginRequired(String),
    #[error("paid content: {0}")]
    PaidContent(String),
    #[error("low storage: available {available_mb} MB, required {required_mb} MB")]
    LowStorage { available_mb: u64, required_mb: u64 },
    #[error("cancelled")]
    Cancelled,
    #[error("no images found: {0}")]
    NoImages(String),
    #[error("no chapters found: {0}")]
    NoChapters(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("io error: {0}")]
    Io(String),
}

#[async_trait]
pub trait WebViewTab: Send + Sync {
    async fn eval_async(&self, script: &str, cancel: &CancellationToken) -> Result<(), String>;
    async fn eval_str(&self, script: &str, cancel: &CancellationToken) -> Result<String, String>;
    async fn html(&self, cancel: &CancellationToken) -> Result<String, String>;
    async fn close(&self);
}

#[async_trait]
pub trait WebViewBridge: Send + Sync {
    fn available(&self) -> bool;
    async fn open(
        &self,
        url: &str,
        user_agent: &str,
        cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopWebViewBridge;

#[async_trait]
impl WebViewBridge for NoopWebViewBridge {
    fn available(&self) -> bool {
        false
    }

    async fn open(
        &self,
        _url: &str,
        _user_agent: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        Err("webview unavailable".to_owned())
    }
}

pub fn tao_client() -> Result<Client, UrlMangaError> {
    Client::builder()
        .user_agent(UA)
        .cookie_store(false)
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| UrlMangaError::Network(e.to_string()))
}

pub fn kiem_tra_url(u: &Url, allow_local: bool) -> Result<(), UrlMangaError> {
    if !matches!(u.scheme(), "http" | "https") {
        return Err(UrlMangaError::InvalidUrl(u.to_string()));
    }
    if allow_local {
        return Ok(());
    }
    let Some(host) = u.host_str() else {
        return Err(UrlMangaError::InvalidUrl("missing host".to_owned()));
    };
    let low = host.to_ascii_lowercase();
    if low == "localhost" || low.ends_with(".localhost") || low.ends_with(".local") {
        return Err(UrlMangaError::InvalidUrl(
            "disallowed local host".to_owned(),
        ));
    }
    if let Ok(ip) = host.trim_matches(['[', ']']).parse::<IpAddr>()
        && (ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || is_private_ip(ip))
    {
        return Err(UrlMangaError::InvalidUrl(
            "disallowed private IP".to_owned(),
        ));
    }
    Ok(())
}

fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

pub fn sach(s: &str) -> String {
    s.replace("\\/", "/")
        .replace("\\u002F", "/")
        .replace("\\u002f", "/")
        .replace("\\u0026", "&")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x2F;", "/")
}

pub fn gop(goc: &Url, raw: &str) -> Option<String> {
    let u = goc.join(&sach(raw.trim())).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string())
}

pub fn duoi_anh(v: &str) -> bool {
    let p = v.split(['?', '#']).next().unwrap_or("").to_lowercase();
    !p.contains(char::is_whitespace)
        && [".jpg", ".jpeg", ".png", ".webp", ".avif", ".gif", ".bmp"]
            .iter()
            .any(|e| p.ends_with(e))
}

pub fn dang_url(v: &str) -> bool {
    v.starts_with("http") || v.starts_with('/')
}

pub fn tot_nhat(s: &str) -> Option<String> {
    let mut tot: Option<(f32, &str)> = None;
    for p in s.split(", ") {
        let mut t = p.split_whitespace();
        let Some(u) = t.next() else { continue };
        let k = t
            .next()
            .and_then(|d| d.trim_end_matches(char::is_alphabetic).parse::<f32>().ok())
            .unwrap_or(1.0);
        if tot.is_none_or(|x| k >= x.0) {
            tot = Some((k, u));
        }
    }
    tot.map(|x| x.1.to_string())
}

pub fn lop_html(html: &str, goc: &Url) -> Vec<String> {
    let d = Html::parse_document(html);
    let tat = Selector::parse("*").unwrap();
    let mut kq = Vec::new();
    for e in d.select(&tat) {
        let v = e.value();
        if matches!(v.name(), "source" | "link" | "meta" | "a") {
            continue;
        }
        let la_anh = matches!(v.name(), "img" | "amp-img");
        let (mut lazy, mut sr, mut chinh): (Option<String>, Option<String>, Option<String>) =
            (None, None, None);
        for (k, g) in v.attrs() {
            let g = g.trim();
            if k.contains("srcset") {
                sr = sr.or_else(|| tot_nhat(g));
            } else if k == "src" {
                if duoi_anh(g) || (la_anh && dang_url(g)) {
                    chinh = Some(g.to_string());
                }
            } else if duoi_anh(g) {
                lazy = lazy.or_else(|| Some(g.to_string()));
            }
        }
        kq.extend(lazy.or(sr).or(chinh).and_then(|u| gop(goc, &u)));
    }
    kq
}

pub fn lop_raw(t: &str, goc: &Url) -> Vec<String> {
    let re = Regex::new(
        r#"(?i)["'(]([^"'()\s<>]+?\.(?:jpe?g|png|webp|avif|gif)(?:\?[^"'()\s<>]*)?)["')]"#,
    )
    .unwrap();
    re.captures_iter(&sach(t))
        .filter_map(|c| gop(goc, &c[1]))
        .collect()
}

pub fn goc_ten(u: &Url) -> String {
    let p: Vec<&str> = u.host_str().unwrap_or("").split('.').collect();
    p[p.len().saturating_sub(2)..].join(".")
}

pub async fn lop_lienket(
    c: &Client,
    html: &str,
    goc: &Url,
    cancel: &CancellationToken,
) -> Vec<String> {
    let ds: Vec<Url> = {
        let d = Html::parse_document(html);
        let sel = Selector::parse(
            "iframe[src], script[src], link[rel=amphtml], link[type*=json], link[as=fetch]",
        )
        .unwrap();
        let mut thay = HashSet::new();
        d.select(&sel)
            .filter_map(|e| {
                goc.join(e.value().attr("src").or(e.value().attr("href"))?)
                    .ok()
            })
            .filter(|u| goc_ten(u) == goc_ten(goc) && thay.insert(u.to_string()))
            .take(10)
            .collect()
    };
    let mut out = Vec::new();
    for u in ds {
        if cancel.is_cancelled() {
            break;
        }
        if let Ok(t) = tai_html(c, u.as_str(), goc.as_str(), cancel).await {
            out.extend(lop_html(&t, &u));
            out.extend(lop_raw(&t, &u));
        }
    }
    out
}

pub fn rac(u: &str, bia: bool) -> bool {
    u.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| RAC.contains(&t) && !(bia && t.starts_with("thumb")))
}

pub fn thu_muc(u: &str) -> String {
    let Ok(p) = Url::parse(u) else {
        return String::new();
    };
    format!(
        "{}{}",
        p.host_str().unwrap_or(""),
        p.path().rsplit_once('/').map_or("", |x| x.0)
    )
}

pub fn dang_ten(u: &str) -> String {
    let Ok(p) = Url::parse(u) else {
        return String::new();
    };
    let ten = p.path().rsplit('/').next().unwrap_or("");
    format!(
        "{}{}",
        p.host_str().unwrap_or(""),
        Regex::new("[A-Za-z0-9]+").unwrap().replace_all(ten, "x")
    )
}

fn nhom(ds: &[String], khoa: fn(&str) -> String, sx: bool) -> Vec<Vec<String>> {
    let mut g: Vec<(String, Vec<String>)> = Vec::new();
    for u in ds {
        let k = khoa(u);
        match g.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1.push(u.clone()),
            None => g.push((k, vec![u.clone()])),
        }
    }
    let mut kq: Vec<Vec<String>> = g.into_iter().map(|x| x.1).collect();
    if sx {
        kq.sort_by_key(|x| std::cmp::Reverse(x.len()));
    }
    kq
}

/// Chapter number shared by every URL path in the group, if any.
fn chap_nhom(g: &[String]) -> Option<f64> {
    let mut it = g.iter().map(|u| {
        Url::parse(u)
            .ok()
            .and_then(|p| so_chap(&percent_decode_str(p.path()).decode_utf8_lossy()))
    });
    let a = it.next()??;
    it.all(|x| x == Some(a)).then_some(a)
}

/// Group candidate image URLs. `hien` is the current chapter number (groups
/// whose URLs carry that number go first). `vi_tri` keeps DOM order instead
/// of sorting groups by size.
pub fn chon(ds: Vec<String>, hien: Option<f64>, vi_tri: bool) -> Vec<Vec<String>> {
    let mut thay = HashSet::new();
    let ds: Vec<String> = ds
        .into_iter()
        .filter(|u| !rac(u, false) && thay.insert(u.clone()))
        .collect();
    let mut kq = nhom(&ds, thu_muc, !vi_tri);
    kq.extend(nhom(&ds, dang_ten, !vi_tri));
    let mut da = HashSet::new();
    kq.retain(|g| g.len() >= TOI_THIEU && da.insert(g.clone()));
    kq.sort_by_key(|g| hien.is_none() || chap_nhom(g) != hien);
    kq.truncate(4);
    kq
}

fn giai_ma_html(bytes: &[u8], ct_charset: Option<&str>, host: &str) -> String {
    if let Some(label) = ct_charset
        && let Some(enc) = encoding_rs::Encoding::for_label(label.as_bytes())
    {
        return enc.decode(bytes).0.into_owned();
    }
    let dau = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase();
    if let Some(label) = dau.split("charset=").nth(1).and_then(|x| {
        x.trim_start_matches(['"', '\'', ' '])
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .next()
            .filter(|s| !s.is_empty())
    }) && let Some(enc) = encoding_rs::Encoding::for_label(label.as_bytes())
    {
        return enc.decode(bytes).0.into_owned();
    }
    let (utf8_text, _, had_err) = encoding_rs::UTF_8.decode(bytes);
    if !had_err {
        return utf8_text.into_owned();
    }
    let mut det = chardetng::EncodingDetector::new();
    det.feed(bytes, true);
    let tld = host.rsplit('.').next().map(str::as_bytes);
    let enc = det.guess(tld, true);
    enc.decode(bytes).0.into_owned()
}

pub fn kiem_tra_chan(html: &str, final_url: &Url) -> Option<UrlMangaError> {
    let path_low = final_url.path().to_ascii_lowercase();
    if [
        "/login",
        "/signin",
        "/sign-in",
        "/auth/login",
        "/account/login",
    ]
    .iter()
    .any(|p| path_low.starts_with(p) || path_low.contains(p))
    {
        return Some(UrlMangaError::LoginRequired(final_url.to_string()));
    }
    if [
        "/subscribe",
        "/paywall",
        "/checkout",
        "/purchase",
        "/vip/buy",
        "/pricing",
    ]
    .iter()
    .any(|p| path_low.starts_with(p) || path_low.contains(p))
    {
        return Some(UrlMangaError::PaidContent(final_url.to_string()));
    }
    if !lop_html(html, final_url).is_empty()
        && chon(lop_html(html, final_url), None, false)
            .iter()
            .any(|g| g.len() >= TOI_THIEU)
    {
        return None;
    }
    let low = html.to_lowercase();
    if low.contains("\"isaccessibleforfree\":false")
        || low.contains("\"isaccessibleforfree\": false")
    {
        return Some(UrlMangaError::PaidContent(final_url.to_string()));
    }
    let doc = Html::parse_document(html);
    let has_pwd = Selector::parse(r#"input[type="password" i]"#)
        .ok()
        .is_some_and(|s| doc.select(&s).next().is_some());
    if has_pwd && meta::danh_sach_chuong(&doc, final_url).is_empty() {
        return Some(UrlMangaError::LoginRequired(final_url.to_string()));
    }
    let wall_text = Selector::parse(
        r#"title, h1, [class*="paywall" i], [id*="paywall" i], [class*="locked" i]"#,
    )
    .ok()
    .map(|s| {
        doc.select(&s)
            .map(|e| e.text().collect::<String>())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    })
    .unwrap_or_default();
    if [
        "sign in to read",
        "login to continue",
        "log in to view",
        "đăng nhập để đọc",
        "vui lòng đăng nhập",
        "登录后阅读",
        "请先登录",
        "ログインが必要",
    ]
    .iter()
    .any(|k| wall_text.contains(k))
    {
        return Some(UrlMangaError::LoginRequired(final_url.to_string()));
    }
    if [
        "subscription required",
        "members only",
        "purchase chapter",
        "unlock with coins",
        "buy coins",
        "vip only",
        "trả phí",
        "mua chương",
        "付费章节",
        "开通vip",
        "有料会員",
        "購入する",
    ]
    .iter()
    .any(|k| wall_text.contains(k))
    {
        return Some(UrlMangaError::PaidContent(final_url.to_string()));
    }
    None
}

pub async fn tai_html(
    c: &Client,
    u: &str,
    rf: &str,
    cancel: &CancellationToken,
) -> Result<String, UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    let r = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        res = c.get(u).header(REFERER, rf).send() => res.map_err(|e| UrlMangaError::Network(e.to_string()))?,
    };
    let status = r.status();
    let final_url = r.url().clone();
    if status.as_u16() == 401 {
        return Err(UrlMangaError::LoginRequired(final_url.to_string()));
    }
    if status.as_u16() == 402 {
        return Err(UrlMangaError::PaidContent(final_url.to_string()));
    }
    let ct_charset = r
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            v.split(';')
                .find_map(|p| p.trim().strip_prefix("charset="))
                .map(|s| s.trim_matches(['"', '\'', ' ']).to_owned())
        });
    let bytes = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        res = r.bytes() => res.map_err(|e| UrlMangaError::Network(e.to_string()))?,
    };
    let host = final_url.host_str().unwrap_or("");
    let html = giai_ma_html(&bytes, ct_charset.as_deref(), host);
    if !status.is_success() {
        if let Some(gate) = kiem_tra_chan(&html, &final_url) {
            return Err(gate);
        }
        return Err(UrlMangaError::Network(format!(
            "HTTP {} for {}",
            status.as_u16(),
            final_url
        )));
    }
    if let Some(gate) = kiem_tra_chan(&html, &final_url) {
        return Err(gate);
    }
    Ok(html)
}

pub async fn lay_byte(
    c: &Client,
    u: &str,
    tc: &str,
    cancel: &CancellationToken,
) -> Option<Vec<u8>> {
    if let Some(d) = u.strip_prefix("data:") {
        return B64.decode(d.split_once(',')?.1).ok();
    }
    let origin = Url::parse(tc)
        .ok()
        .map(|p| format!("{}/", p.origin().ascii_serialization()));
    let rf = [Some(tc.to_string()), origin, None];
    for (i, r) in rf.iter().enumerate() {
        if cancel.is_cancelled() {
            return None;
        }
        let mut q = c
            .get(u)
            .header(ACCEPT, "image/avif,image/webp,image/apng,image/*,*/*;q=0.8");
        if let Some(r) = r {
            q = q.header(REFERER, r.as_str());
        }
        let resp = tokio::select! {
            biased;
            () = cancel.cancelled() => return None,
            res = q.send() => res.ok(),
        };
        if let Some(r) = resp
            && r.status().is_success()
            && let Ok(b) = r.bytes().await
        {
            return Some(b.to_vec());
        }
        let delay = Duration::from_millis(300 * (u64::try_from(i).unwrap_or(0) + 1));
        tokio::select! {
            biased;
            () = cancel.cancelled() => return None,
            () = tokio::time::sleep(delay) => {}
        }
    }
    None
}

pub async fn tai_ve(
    c: &Client,
    ds: &[String],
    tc: &str,
    cancel: &CancellationToken,
) -> Vec<Option<Vec<u8>>> {
    let sem = Arc::new(Semaphore::new(4));
    let mut handles = Vec::with_capacity(ds.len());
    for u in ds {
        let sem_ref = Arc::clone(&sem);
        let c_ref = c.clone();
        let u_owned = u.clone();
        let tc_owned = tc.to_owned();
        let cancel_ref = cancel.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem_ref.acquire().await else {
                return None;
            };
            lay_byte(&c_ref, &u_owned, &tc_owned, &cancel_ref).await
        }));
    }
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        out.push(h.await.ok().flatten());
    }
    out
}

pub fn dinh_dang(b: &[u8]) -> Option<&'static str> {
    match b {
        [0xFF, 0xD8, 0xFF, ..] => Some("jpg"),
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', ..] => Some("avif"),
        [b'B', b'M', ..] => Some("bmp"),
        _ => None,
    }
}

fn find_existing_slot(dir: &Path, idx: usize) -> Option<(PathBuf, String)> {
    let prefix = format!(".slot_{idx:04}.");
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(ext) = name.strip_prefix(&prefix)
            && !ext.ends_with(".tmp")
            && entry.path().is_file()
        {
            return Some((entry.path(), ext.to_owned()));
        }
    }
    None
}

fn cleanup_slots(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(".slot_") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

pub async fn tai_luu(
    c: &Client,
    ds: &[String],
    tc: &str,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
) -> Result<usize, UrlMangaError> {
    if ds.len() < TOI_THIEU {
        return Ok(0);
    }
    fs::create_dir_all(dir).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    let total = ds.len();
    let sem = Arc::new(Semaphore::new(4));
    let done_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(total);

    for (idx, u) in ds.iter().enumerate() {
        if let Some((_, _)) = find_existing_slot(dir, idx) {
            let d = done_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if let Some(cb) = on_img {
                cb(d, total);
            }
            continue;
        }
        let sem_ref = Arc::clone(&sem);
        let c_ref = c.clone();
        let u_owned = u.clone();
        let tc_owned = tc.to_owned();
        let dir_owned = dir.to_path_buf();
        let cancel_ref = cancel.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem_ref.acquire().await else {
                return false;
            };
            if cancel_ref.is_cancelled() {
                return false;
            }
            let Some(b) = lay_byte(&c_ref, &u_owned, &tc_owned, &cancel_ref).await else {
                return false;
            };
            let Some(ext) = dinh_dang(&b) else {
                return false;
            };
            let (w, h) =
                imagesize::blob_size(&b).map_or((usize::MAX, usize::MAX), |s| (s.width, s.height));
            if w < 300 || h < 300 {
                return false;
            }
            let tmp = dir_owned.join(format!(".slot_{idx:04}.{ext}.tmp"));
            let dst = dir_owned.join(format!(".slot_{idx:04}.{ext}"));
            if fs::write(&tmp, &b).is_ok() && fs::rename(&tmp, &dst).is_ok() {
                true
            } else {
                let _ = fs::remove_file(&tmp);
                false
            }
        }));
    }

    for h in handles {
        let _ = h.await;
        let d = done_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if let Some(cb) = on_img {
            cb(d, total);
        }
    }

    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }

    let mut valid_slots = Vec::new();
    for idx in 0..total {
        if let Some((path, ext)) = find_existing_slot(dir, idx) {
            valid_slots.push((path, ext));
        }
    }
    if valid_slots.len() < TOI_THIEU {
        cleanup_slots(dir);
        return Ok(0);
    }
    for (i, (slot_path, ext)) in valid_slots.iter().enumerate() {
        let final_path = dir.join(format!("{:03}.{ext}", i + 1));
        fs::rename(slot_path, &final_path).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    }
    cleanup_slots(dir);
    Ok(valid_slots.len())
}

pub async fn lop_web(
    url: &str,
    web: &dyn WebViewBridge,
    c: &Client,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    hien: Option<f64>,
) -> Result<Option<(usize, Vec<String>, String)>, UrlMangaError> {
    if !web.available() {
        return Ok(None);
    }
    let Ok(tab) = web.open(url, UA, cancel).await else {
        return Ok(None);
    };
    let mut result = Ok(None);
    let hien = match hien {
        Some(h) => Some(h),
        None => tab
            .html(cancel)
            .await
            .ok()
            .and_then(|c| chap_noi_dung(&Html::parse_document(&c))),
    };
    for vong in 0..6 {
        if cancel.is_cancelled() {
            result = Err(UrlMangaError::Cancelled);
            break;
        }
        let _ = tab.eval_async(CUON, cancel).await;
        let Ok(s) = tab.eval_str(THU, cancel).await else {
            continue;
        };
        let canvas = vong % 2 == 0;
        let mut muc: Vec<Vec<&str>> = s
            .lines()
            .map(|l| l.splitn(4, '\t').collect::<Vec<_>>())
            .filter(|m| m.len() == 4 && (m[0] == "d") == canvas)
            .collect();
        let rong = |m: &Vec<&str>| m[2].parse::<f64>().unwrap_or(0.0);
        let lon = muc.iter().map(rong).fold(0.0, f64::max);
        muc.retain(|m| rong(m) >= 0.6 * lon);
        let mut ds = Vec::new();
        for m in muc {
            if canvas {
                if let Ok(data_url) = tab.eval_str(&LAY.replace("@N", m[1]), cancel).await
                    && data_url.starts_with("data:image/")
                {
                    ds.push(data_url);
                }
            } else {
                ds.push(m[3].to_string());
            }
        }
        if canvas {
            if ds.len() >= TOI_THIEU {
                match tai_luu(c, &ds, url, dir, cancel, on_img).await {
                    Ok(n) if n > 0 => {
                        let dom = tab.html(cancel).await.unwrap_or_default();
                        result = Ok(Some((n, ds, dom)));
                        break;
                    }
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                    _ => {}
                }
            }
        } else {
            let mut matched = false;
            for g in chon(ds, hien, true) {
                match tai_luu(c, &g, url, dir, cancel, on_img).await {
                    Ok(n) if n > 0 => {
                        let dom = tab.html(cancel).await.unwrap_or_default();
                        result = Ok(Some((n, g, dom)));
                        matched = true;
                        break;
                    }
                    Err(e) => {
                        result = Err(e);
                        matched = true;
                        break;
                    }
                    _ => {}
                }
            }
            if matched {
                break;
            }
        }
    }
    tab.close().await;
    result
}

/// Rendered page seen through the `WebView`: DOM plus a chapter-page verdict.
#[derive(Debug, Clone, Default)]
pub struct WebXemTruoc {
    pub dom: String,
    /// Image URLs of the detected page group (empty for canvas pages).
    pub trang: Vec<String>,
    pub la_chuong: bool,
}

/// Light `WebView` probe used on import/update: scroll, read the rendered DOM and
/// decide whether the page is a chapter. Never downloads or stores images.
pub async fn web_xem_truoc(
    url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
) -> Result<Option<WebXemTruoc>, UrlMangaError> {
    if !web.available() {
        return Ok(None);
    }
    let Ok(tab) = web.open(url, UA, cancel).await else {
        return Ok(None);
    };
    let hien = tab
        .html(cancel)
        .await
        .ok()
        .and_then(|c| chap_noi_dung(&Html::parse_document(&c)));
    let mut out = WebXemTruoc::default();
    let mut cancelled = false;
    for _ in 0..2 {
        if cancel.is_cancelled() {
            cancelled = true;
            break;
        }
        let _ = tab.eval_async(CUON, cancel).await;
        let Ok(s) = tab.eval_str(THU, cancel).await else {
            continue;
        };
        let muc: Vec<Vec<&str>> = s
            .lines()
            .map(|l| l.splitn(4, '\t').collect::<Vec<_>>())
            .filter(|m| m.len() == 4)
            .collect();
        let canvases = muc.iter().filter(|m| m[0] == "d").count();
        let ds: Vec<String> = muc
            .iter()
            .filter(|m| m[0] == "u")
            .map(|m| m[3].to_string())
            .collect();
        if let Some(first) = chon(ds, hien, true).into_iter().next() {
            out.trang = first;
            out.la_chuong = true;
        } else if canvases >= TOI_THIEU {
            out.la_chuong = true;
        }
        if out.la_chuong {
            break;
        }
    }
    out.dom = tab.html(cancel).await.unwrap_or_default();
    tab.close().await;
    if cancelled {
        return Err(UrlMangaError::Cancelled);
    }
    Ok(Some(out))
}

pub fn ten_thu_muc(u: &Url) -> String {
    let s: String = format!(
        "{}{}_{}",
        u.host_str().unwrap_or("web"),
        percent_decode_str(u.path()).decode_utf8_lossy(),
        percent_decode_str(u.query().unwrap_or("")).decode_utf8_lossy()
    )
    .chars()
    .map(|c| {
        if "\\/:*?\"<>|".contains(c) || c.is_control() {
            '_'
        } else {
            c
        }
    })
    .collect();
    s.trim_matches(|c: char| c == '_' || c == '.' || c == ' ')
        .chars()
        .take(80)
        .collect()
}

pub fn doc_cache(root: &Path, h: &str) -> Option<usize> {
    fs::read_to_string(root.join(".lop"))
        .ok()?
        .lines()
        .find_map(|l| {
            let (a, b) = l.split_once('\t')?;
            if a == h {
                b.trim().parse::<usize>().ok().filter(|&k| k < 4)
            } else {
                None
            }
        })
}

pub fn ghi_cache(root: &Path, h: &str, k: usize) {
    let path = root.join(".lop");
    let cu = fs::read_to_string(&path).unwrap_or_default();
    let mut m: Vec<String> = cu
        .lines()
        .filter(|l| !l.starts_with(&format!("{h}\t")))
        .map(String::from)
        .collect();
    m.push(format!("{h}\t{k}"));
    let _ = fs::create_dir_all(root);
    let tmp = root.join(".lop.tmp");
    if fs::write(&tmp, m.join("\n")).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

pub fn ghi_loi(root: &Path, u: &str, detail: &str) {
    let _ = fs::create_dir_all(root);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("loi.log"))
    {
        let _ = writeln!(f, "{u}\t{detail}");
    }
}
