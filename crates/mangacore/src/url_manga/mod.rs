#![expect(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::unwrap_used,
    clippy::fn_params_excessive_bools,
    clippy::manual_is_variant_and,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::needless_raw_string_hashes,
    clippy::many_single_char_names,
    reason = "url_manga port preserving main.rs structure"
)]

pub mod discover;
pub mod download;
pub mod failure;
pub mod meta;
pub mod rating_sources;
pub mod update_check;

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use percent_encoding::percent_decode_str;
use regex::Regex;
use reqwest::Client;
use reqwest::header::{
    ACCEPT, ACCEPT_LANGUAGE, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue, REFERER,
    USER_AGENT,
};
use scraper::{Html, Selector};
use tokio::sync::Semaphore;
use url::Url;

use crate::http::CancellationToken;
use meta::{chapter_number_from_doc, extract_chapter_number_str};

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
pub const URL_MANGA_HARD_TIMEOUT_SECS: u64 = 23;
pub const MIN_PAGE_COUNT: usize = 3;

pub async fn run_with_hard_deadline<T, Fut>(
    cancel: &CancellationToken,
    limit: Duration,
    timeout_label: &str,
    work: impl FnOnce(CancellationToken) -> Fut,
) -> Result<T, UrlMangaError>
where
    Fut: std::future::Future<Output = Result<T, UrlMangaError>>,
{
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    let child = CancellationToken::new();
    let timed_out = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let parent_c = cancel.clone();
    let child_c = child.clone();
    let timed_c = Arc::clone(&timed_out);
    let guard = tokio::spawn(async move {
        tokio::select! {
            biased;
            () = parent_c.cancelled() => {
                child_c.cancel();
            }
            () = tokio::time::sleep(limit) => {
                timed_c.store(true, Ordering::Release);
                child_c.cancel();
            }
        }
    });
    let res = tokio::select! {
        biased;
        r = work(child.clone()) => r,
        () = child.cancelled() => {
            if timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() {
                Err(UrlMangaError::Network(format!("{timeout_label} timed out ({}s)", limit.as_secs())))
            } else {
                Err(UrlMangaError::Cancelled)
            }
        }
    };
    guard.abort();
    match res {
        Err(UrlMangaError::Cancelled)
            if timed_out.load(Ordering::Acquire) && !cancel.is_cancelled() =>
        {
            Err(UrlMangaError::Network(format!(
                "{timeout_label} timed out ({}s)",
                limit.as_secs()
            )))
        }
        other => other,
    }
}
pub const JUNK_TOKENS: &[&str] = &[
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
    "sticker",
    "stickers",
    "emoticon",
    "emoticons",
    "emote",
    "emotes",
    "smiley",
    "smilies",
    "reaction",
    "reactions",
    "meme",
    "memes",
    "comment",
    "comments",
    "cmt",
    "disqus",
    "giscus",
    "utterances",
    "tenor",
    "giphy",
    "klipy",
    "binhluan",
    "sticon",
    "stamp",
    "stamps",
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
    "qr",
    "qrcode",
    "erweima",
    "ewm",
    "wechat",
    "weibo",
    "promo",
    "campaign",
    "recommend",
    "advertise",
    "betting",
    "casino",
];
pub const NEXT_LABELS: &[&str] = &[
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
pub const PREV_LABELS: &[&str] = &[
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
pub const CHAPTER_LABELS: &[&str] = &[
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
pub const PAGE_LABELS: &[&str] = &["page", "trang", "ページ", "页", "페이지", "página", "seite"];
pub const SCROLL_SCRIPT: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const u0=location.href;const t0=Date.now();const bad=/(?:^|[-_\s])(banner|promo|recommend|related|sidebar|widget|modal|popup|dialog|qrcode|qr-code|qr-dialog|view-dialog|down-qr|weixin|wechat|erweima|ewm|download|app-down|vip|vip-box|vip-tip|float-box|fixed-bar|avatar|social|share|advert|ads?|guess|carousel|swiper|more-comic|other-manga|card-list|comic-card|hot-list|footer|header|navbar|cmt|disqus|giscus|utterances|reply|replies|sticker|emoticon|emote|reaction|meme|chat|shoutbox|binh-?luan)(?:$|[-_\s])|comment|nt_comments|fb-comments/i;const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|grey|transparent|1x1)\.(?:gif|png|jpg|svg)/i;const isBad=e=>{for(let p=e;p&&p.nodeType===1;p=p.parentElement){if(/^(HEADER|NAV|FOOTER|ASIDE)$/.test(p.tagName))return true;const ci=(p.className&&typeof p.className==='string'?p.className:'')+' '+(p.id||'');if(bad.test(ci))return true;try{if(getComputedStyle(p).position==='fixed')return true}catch(_){}if(p.tagName==='A'){const h=(p.getAttribute('href')||'').trim();if(h&&h!=='#'&&!/^javascript:/i.test(h)&&!/\.(jpe?g|png|webp|avif|gif|bmp)(\?|$)/i.test(h))return true}}return false};if(!Array.isArray(window.__rtmagaScrollImgs))window.__rtmagaScrollImgs=[];const seen=new Set(window.__rtmagaScrollImgs.map(x=>x[1]));const snap=()=>{for(const e of document.querySelectorAll('img')){if(isBad(e))continue;const r=e.getBoundingClientRect();let u=e.currentSrc||e.src||'';if(!u||ph.test(u)||/^data:image\/gif/i.test(u)){const ds=e.getAttribute('data-src')||e.getAttribute('data-original')||e.getAttribute('data-lazy-src')||'';if(ds&&!ph.test(ds))u=ds;else continue}if(!/^https?:/i.test(u))continue;const nw=e.naturalWidth||0,nh=e.naturalHeight||0;if(e.complete&&nw>0&&(nw<240||nh<240))continue;if(e.complete&&nw>0&&nw===nh&&nw<=600)continue;if(e.complete&&nh>0&&((nh<=540&&nw>nh*1.42)||nw>nh*2.35))continue;let rw=Math.max(nw,Math.round(r.width||0),Number(e.getAttribute('data-w')||0));let rh=Math.max(nh,Math.round(r.height||0),Number(e.getAttribute('data-h')||0));if((rw<240||rh<240)&&!e.complete&&nw===0&&!(r.height>0&&r.height<120)){const sl=e.closest('[data-page],[data-page-number],[data-page-index]');if(sl){const sr=sl.getBoundingClientRect();rw=Math.max(rw,Math.round(sr.width||0));rh=Math.max(rh,Math.round(sr.height||0))}}if(rw<240||rh<240)continue;if(!seen.has(u)){seen.add(u);window.__rtmagaScrollImgs.push([Math.round(r.width||rw),u.slice(0,2048)])}}};const visitSlot=async el=>{try{el.scrollIntoView({block:'center',behavior:'instant'})}catch(_){}document.dispatchEvent(new Event('scroll'));window.dispatchEvent(new Event('scroll'));await Promise.race([new Promise(r=>requestAnimationFrame(r)),w(90)]);await w(45);snap()};const slots=[...document.querySelectorAll('[data-page],[data-page-number],[data-page-index]')].filter(el=>{if(isBad(el)||/^(A|BUTTON|LI|SPAN|OPTION|INPUT)$/.test(el.tagName))return false;const r=el.getBoundingClientRect();return r.width>=200&&r.height>=120});snap();if(slots.length>=4){const step=slots.length>24?3:(slots.length>12?2:1);for(let si=0;si<slots.length&&location.href===u0&&Date.now()-t0<6500;si+=step){await visitSlot(slots[si])}if(location.href===u0&&Date.now()-t0<6500){await visitSlot(slots[slots.length-1])}for(const sl of slots){if(location.href!==u0||Date.now()-t0>=6500||window.__rtmagaScrollImgs.length>=slots.length)break;const im=sl.querySelector('img');const u=im?(im.currentSrc||im.src||''):'';if(!u||ph.test(u)||!seen.has(u))await visitSlot(sl)}if(window.__rtmagaScrollImgs.length>=Math.max(4,Math.floor(slots.length*0.85)))return 'ok'}const waitVis=async()=>{const pend=[...document.querySelectorAll('img')].some(e=>{if(isBad(e)||e.complete)return false;const u=e.currentSrc||e.src||'';if(!/^https?:/i.test(u)||ph.test(u))return false;const r=e.getBoundingClientRect();return r.bottom>0&&r.top<innerHeight&&r.width>=200&&r.height>=200});if(pend)await w(45)};let k=[],h=[],d=0,y='';const docH=()=>Math.max(document.documentElement.scrollHeight||0,document.body?document.body.scrollHeight:0);const xong=()=>scrollY+innerHeight>=docH()-4&&k.every(e=>e.scrollTop+e.clientHeight>=e.scrollHeight-4);for(let i=0;i<80&&d<2&&location.href===u0&&Date.now()-t0<5500;i++){if(i%20===0){const all=[...document.querySelectorAll('*')];k=all.filter(e=>e.scrollHeight>e.clientHeight+80&&(/auto|scroll|overlay/.test(getComputedStyle(e).overflowY)||(e.clientHeight>=innerHeight*0.4&&e.querySelectorAll('img,canvas').length>=2)));h=all.filter(e=>e.scrollWidth>e.clientWidth+200&&/auto|scroll|overlay/.test(getComputedStyle(e).overflowX))}scrollBy(0,Math.max(700,Math.round(innerHeight*1.05)));document.dispatchEvent(new Event('scroll'));window.dispatchEvent(new Event('scroll'));k.forEach(e=>{const st=Math.max(700,Math.round(e.clientHeight*1.05));e.scrollTop=Math.min(e.scrollHeight,e.scrollTop+st);e.dispatchEvent(new Event('scroll'))});h.forEach(e=>{e.scrollBy(-e.clientWidth*0.8,0);e.scrollBy(e.clientWidth*0.8,0)});await w(55);await waitVis();snap();const s=docH()+':'+k.map(e=>e.scrollHeight+','+Math.round(e.scrollTop)).join()+':'+h.map(e=>e.scrollLeft).join();d=xong()&&s===y?d+1:0;y=s}for(let j=0;j<2;j++){const pend=[...document.querySelectorAll('img')].some(e=>{if(isBad(e)||e.complete)return false;const u=e.currentSrc||e.src||'';if(!/^https?:/i.test(u)||ph.test(u))return false;const r=e.getBoundingClientRect();return Math.max(r.width||0,Number(e.getAttribute('data-w')||0))>=240&&Math.max(r.height||0,Number(e.getAttribute('data-h')||0))>=240});if(!pend)break;await w(60)}snap();return 'ok'})()"#;
pub const SERIES_SCROLL_SCRIPT: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const t0=Date.now();let lastH=0;for(let i=0;i<8&&Date.now()-t0<2200;i++){const h=Math.max(document.documentElement.scrollHeight||0,document.body?document.body.scrollHeight:0);window.scrollTo(0,Math.min(h,scrollY+Math.max(900,innerHeight*2)));window.dispatchEvent(new Event('scroll'));for(const box of document.querySelectorAll('div,section,ul,ol,main')){try{if(box.scrollHeight>box.clientHeight+120&&/auto|scroll|overlay/.test(getComputedStyle(box).overflowY)&&box.querySelectorAll('a[href]').length>=3){box.scrollTop=box.scrollHeight;box.dispatchEvent(new Event('scroll'))}}catch(_){}}await w(70);const nh=Math.max(document.documentElement.scrollHeight||0,document.body?document.body.scrollHeight:0);if(scrollY+innerHeight>=nh-8&&nh===lastH)break;lastH=nh}return 'ok'})()"#;
pub const WAIT_SPA: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const bad=/(?:^|[-_\s])(banner|promo|recommend|related|sidebar|widget|modal|popup|dialog|qrcode|qr-code|qr-dialog|view-dialog|down-qr|weixin|wechat|erweima|ewm|download|app-down|vip|vip-box|vip-tip|float-box|fixed-bar|avatar|social|share|advert|ads?|guess|carousel|swiper|more-comic|other-manga|card-list|comic-card|hot-list|footer|header|navbar|cmt|disqus|giscus|utterances|reply|replies|sticker|emoticon|emote|reaction|meme|chat|shoutbox|binh-?luan)(?:$|[-_\s])|comment|nt_comments|fb-comments/i;const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|grey|transparent|1x1)\.(?:gif|png|jpg|svg)/i;const isBad=e=>{for(let p=e;p&&p.nodeType===1;p=p.parentElement){if(/^(HEADER|NAV|FOOTER|ASIDE)$/.test(p.tagName))return true;const ci=(p.className&&typeof p.className==='string'?p.className:'')+' '+(p.id||'');if(bad.test(ci))return true;try{if(getComputedStyle(p).position==='fixed')return true}catch(_){}if(p.tagName==='A'){const h=(p.getAttribute('href')||'').trim();if(h&&h!=='#'&&!/^javascript:/i.test(h)&&!/\.(jpe?g|png|webp|avif|gif|bmp)(\?|$)/i.test(h))return true}}return false};const visC=c=>{const st=getComputedStyle(c);if(st.display==='none'||st.visibility==='hidden'||parseFloat(st.opacity||'1')<=0.01)return false;const r=c.getBoundingClientRect();return r.width>=16&&r.height>=16&&Math.max(c.width||0,r.width||0)>=200&&Math.max(c.height||0,r.height||0)>=200};const bgRx=/url\(\s*["']?(?:blob:|data:image\/(?!svg))/i;for(let i=0;i<28;i++){const cs=[...document.querySelectorAll('canvas')].filter(visC);if(cs.length>=1){await w(140);return 'canvas'}const bl=[...document.querySelectorAll('div,section,figure,li')].filter(e=>{if(isBad(e))return false;const st=getComputedStyle(e);if(st.display==='none'||st.visibility==='hidden'||parseFloat(st.opacity||'1')<=0.01)return false;if(!bgRx.test(st.backgroundImage||''))return false;const r=e.getBoundingClientRect();return r.width>=200&&r.height>=200});if(bl.length>=1){await w(140);return 'blob'}const slots=[...document.querySelectorAll('[data-page],[data-page-number],[data-page-index]')].filter(s=>!isBad(s));if(slots.length>=4){const hasSlotImg=slots.some(s=>{const im=s.querySelector('img');if(!im||isBad(im))return false;const u=im.currentSrc||im.src||'';return /^https?:/i.test(u)&&!ph.test(u)});if(hasSlotImg){await w(100);return 'slot'}}const im=[...document.querySelectorAll('img')].filter(e=>{if(isBad(e))return false;const st=getComputedStyle(e);if(st.display==='none'||st.visibility==='hidden'||parseFloat(st.opacity||'1')<=0.01)return false;const u=e.currentSrc||e.src||'';if(!u||ph.test(u)||/^data:image\/gif/i.test(u)||!/^https?:/i.test(u))return false;const nw=e.naturalWidth||0,nh=e.naturalHeight||0;if(e.complete&&nw>0&&(nw<240||nh<240))return false;if(e.complete&&nw>0&&nw===nh&&nw<=600)return false;if(e.complete&&nh>0&&((nh<=540&&nw>nh*1.42)||nw>nh*2.35))return false;const r=e.getBoundingClientRect();return Math.max(nw,r.width||0)>=240&&Math.max(nh,r.height||0)>=240});if(im.length>=3){await w(100);return 'img'}await w(120)}return 'timeout'})()"#;
pub const COLLECT_IMGS_SCRIPT: &str = r#"(()=>{const bad=/(?:^|[-_\s])(banner|promo|recommend|related|sidebar|widget|modal|popup|dialog|qrcode|qr-code|qr-dialog|view-dialog|down-qr|weixin|wechat|erweima|ewm|download|app-down|vip|vip-box|vip-tip|float-box|fixed-bar|avatar|social|share|advert|ads?|guess|carousel|swiper|more-comic|other-manga|card-list|comic-card|hot-list|footer|header|navbar|cmt|disqus|giscus|utterances|reply|replies|sticker|emoticon|emote|reaction|meme|chat|shoutbox|binh-?luan)(?:$|[-_\s])|comment|nt_comments|fb-comments/i;const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|grey|transparent|1x1)\.(?:gif|png|jpg|svg)/i;const isBadImg=e=>{for(let p=e;p&&p.nodeType===1;p=p.parentElement){if(/^(HEADER|NAV|FOOTER|ASIDE)$/.test(p.tagName))return true;const ci=(p.className&&typeof p.className==='string'?p.className:'')+' '+(p.id||'');if(bad.test(ci))return true;try{if(getComputedStyle(p).position==='fixed')return true}catch(_){}if(p.tagName==='A'){const h=(p.getAttribute('href')||'').trim();if(h&&h!=='#'&&!/^javascript:/i.test(h)&&!/\.(jpe?g|png|webp|avif|gif|bmp)(\?|$)/i.test(h))return true}}return false};const domRows=[];const domSeen=new Set();let n=0;for(const e of document.querySelectorAll('img,canvas')){const c=e.tagName==='CANVAS';if(!c&&isBadImg(e))continue;const r=e.getBoundingClientRect();if(c){const st=getComputedStyle(e);if(st.display==='none'||st.visibility==='hidden'||parseFloat(st.opacity||'1')<=0.01||r.width<16||r.height<16)continue}const nw=c?0:(e.naturalWidth||0),nh=c?0:(e.naturalHeight||0);if(!c&&e.complete&&nw>0&&(nw<240||nh<240))continue;if(!c&&e.complete&&nw>0&&nw===nh&&nw<=600)continue;if(!c&&e.complete&&nh>0&&((nh<=540&&nw>nh*1.42)||nw>nh*2.35))continue;let w=c?Math.max(e.width||0,Math.round(r.width||0)):Math.max(nw,Math.round(r.width||0),Number(e.getAttribute('data-w')||0));let h=c?Math.max(e.height||0,Math.round(r.height||0)):Math.max(nh,Math.round(r.height||0),Number(e.getAttribute('data-h')||0));if(!c&&(w<240||h<240)&&!e.complete&&nw===0&&!(r.height>0&&r.height<120)){const sl=e.closest('[data-page],[data-page-number],[data-page-index]');if(sl){const sr=sl.getBoundingClientRect();w=Math.max(w,Math.round(sr.width||0));h=Math.max(h,Math.round(sr.height||0))}}if(w<240||h<240)continue;let u=c?'':(e.currentSrc||e.src||'');if(!c&&(!u||ph.test(u)||/^data:image\/gif/i.test(u))){const ds=e.getAttribute('data-src')||e.getAttribute('data-original')||e.getAttribute('data-lazy-src')||'';if(ds&&!ph.test(ds))u=ds;else continue}if(!c&&!u)continue;e.dataset.rtx=n;const su=c?'':u.slice(0,2048);if(su)domSeen.add(su);domRows.push({row:(c||/^(blob|data):/.test(su)?'d':'u')+'\t'+n+'\t'+Math.round(r.width||w)+'\t'+su,url:su,isU:!c&&!/^(blob|data):/.test(su)});n++}const bgRx=/url\(\s*["']?((?:blob:|data:image\/(?!svg))[^"')]+)["']?\s*\)/i;for(const e of document.querySelectorAll('div,section,figure,li')){if(isBadImg(e))continue;const st=getComputedStyle(e);if(st.display==='none'||st.visibility==='hidden'||parseFloat(st.opacity||'1')<=0.01)continue;const m=(st.backgroundImage||'').match(bgRx);if(!m||!m[1])continue;const r=e.getBoundingClientRect();const w=Math.round(r.width||0),h=Math.round(r.height||0);if(w<200||h<200)continue;const su=m[1].slice(0,2048);if(domSeen.has(su))continue;domSeen.add(su);e.dataset.rtx=n;domRows.push({row:'d\t'+n+'\t'+w+'\t'+su,url:su,isU:false});n++}const scrollArr=Array.isArray(window.__rtmagaScrollImgs)?window.__rtmagaScrollImgs:[];const domUCount=domRows.filter(x=>x.isU).length;const o=[];const seenU=new Set();if(scrollArr.length>domUCount){for(const pair of scrollArr){const w=pair[0]||0,su=pair[1]||'';if(su&&!seenU.has(su)){seenU.add(su);o.push('u\t-1\t'+w+'\t'+su)}}for(const item of domRows){if(!item.url||!seenU.has(item.url)){if(item.url)seenU.add(item.url);o.push(item.row)}}}else{for(const item of domRows){if(item.url)seenU.add(item.url);o.push(item.row)}for(const pair of scrollArr){const w=pair[0]||0,su=pair[1]||'';if(su&&!seenU.has(su)){seenU.add(su);o.push('u\t-1\t'+w+'\t'+su)}}}return o.join('\n')})()"#;
pub const COLLECT_GLOBAL_IMG_ARRAYS: &str = r#"(()=>{const imgRx=/^https?:\/\/[^"'\s<>]+\.(?:jpe?g|png|webp|avif|gif)(?:![A-Za-z0-9._-]{1,24}|-[A-Za-z0-9._-]{2,24}|\.h)?(?:\?[^"'\s<>]*)?$/i;const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|logo|icon|avatar|banner|thumb)/i;let best=[];for(const k of Object.keys(window)){if(k.startsWith('__rtmaga'))continue;let v;try{v=window[k]}catch(_){continue}if(!Array.isArray(v)||v.length<3||v.length>300)continue;const urls=[];for(const item of v){if(typeof item==='string'){const s=item.trim();if(imgRx.test(s)&&!ph.test(s))urls.push(s)}}if(urls.length>=3&&urls.length*5>=v.length*4&&urls.length>best.length)best=urls}return best.join('\n')})()"#;
pub const TRY_SWITCH_SCROLL_MODE: &str = r#"(()=>{const rx=/^(?:卷轴|卷軸|条漫|條漫|下拉阅读|下拉閱讀|连续阅读|連續閱讀|长图|長圖|long\s*strip|webtoon|all\s*pages|scroll\s*mode)$/i;let target=null;for(const el of document.querySelectorAll('#readModeMenu,[id*="readmode" i],[class*="readmode" i],[id*="read-mode" i],[class*="read-mode" i],a,button,li,[role="button"]')){const txt=(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();const ttl=(el.getAttribute('title')||el.getAttribute('aria-label')||'').trim();if(txt.length>24)continue;if(rx.test(txt)||rx.test(ttl)){target=el;break}}if(!target)return 'NONE';setTimeout(()=>{try{target.click()}catch(_){}},0);return 'CLICKED'})()"#;
pub const HAS_PAGED_IMG_TRIGGER: &str = r#"(()=>{if(document.querySelectorAll('[data-page],[data-page-number],[data-page-index]').length>=4)return '0';const chNext=/下一[章话話回节節]|next\s*chapter|阅览下一章节|閱覽下一章節|下章/i;const pgNext=/^(?:下一[页頁]|next\s*page|次へ|次のページ|다음\s*페이지|trang\s*(?:sau|tiếp))$/i;const jsNext=/shownext|nextpage|next_page|gonext|nextimg/i;if(document.querySelector('#pageNext,#nextPage,.nextpage,.next-page,.page-next'))return '1';for(const el of document.querySelectorAll('a,button,[role="button"]')){const h=(el.getAttribute('href')||'').trim();const txt=(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();const ttl=(el.getAttribute('title')||el.getAttribute('aria-label')||'').trim();const all=txt+' '+ttl;if(chNext.test(all))continue;if(/^javascript:/i.test(h)&&jsNext.test(h))return '1';const r=el.getBoundingClientRect();if((r.width>0&&r.height>0)&&(pgNext.test(txt)||pgNext.test(ttl)))return '1'}return '0'})()"#;
pub const READ_MAIN_IMG_STATE: &str = r#"(()=>{const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|grey|transparent|1x1)\.(?:gif|png|jpg|svg)/i;const bad=/(?:^|[-_\s])(banner|promo|recommend|related|sidebar|widget|modal|popup|dialog|qrcode|qr-code|qr-dialog|view-dialog|down-qr|weixin|wechat|erweima|ewm|download|app-down|vip|vip-box|vip-tip|float-box|fixed-bar|avatar|social|share|advert|ads?|guess|carousel|swiper|footer|header|navbar|cmt|disqus|giscus|utterances|reply|replies|sticker|emoticon|emote|reaction|meme|chat|shoutbox|binh-?luan)(?:$|[-_\s])|comment|nt_comments|fb-comments/i;const isBad=e=>{for(let p=e;p&&p.nodeType===1;p=p.parentElement){if(/^(HEADER|NAV|FOOTER|ASIDE)$/.test(p.tagName))return true;const ci=(p.className&&typeof p.className==='string'?p.className:'')+' '+(p.id||'');if(bad.test(ci))return true;try{if(getComputedStyle(p).position==='fixed')return true}catch(_){}}return false};let best='',area=0;for(const e of document.querySelectorAll('img')){if(isBad(e))continue;const u=e.currentSrc||e.src||'';if(!/^https?:/i.test(u)||ph.test(u))continue;const nw=e.naturalWidth||0,nh=e.naturalHeight||0;if(!e.complete||nw<240||nh<240)continue;if(nw===nh&&nw<=600)continue;if((nh<=540&&nw>nh*1.42)||nw>nh*1.65)continue;const a=nw*nh;if(a>area){area=a;best=u}}return location.pathname+'\t'+best})()"#;
pub const CLICK_PAGED_IMG_NEXT: &str = r#"(()=>{const chNext=/下一[章话話回节節]|next\s*chapter|阅览下一章节|閱覽下一章節|下章/i;const pgNext=/^(?:下一[页頁]|next\s*page|次へ|次のページ|다음\s*페이지|trang\s*(?:sau|tiếp))$/i;const jsNext=/shownext|nextpage|next_page|gonext|nextimg/i;let target=document.querySelector('#pageNext,#nextPage,.nextpage,.next-page,.page-next');if(!target){for(const el of document.querySelectorAll('a,button,[role="button"]')){const h=(el.getAttribute('href')||'').trim();const txt=(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();const ttl=(el.getAttribute('title')||el.getAttribute('aria-label')||'').trim();const all=txt+' '+ttl;if(chNext.test(all))continue;if(/^javascript:/i.test(h)&&jsNext.test(h)){target=el;break}const r=el.getBoundingClientRect();if((r.width>0&&r.height>0)&&(pgNext.test(txt)||pgNext.test(ttl))){target=el;break}}}if(!target)return 'NONE';setTimeout(()=>{try{target.click()}catch(_){}},0);return 'CLICKED'})()"#;
pub const EXTRACT_MEDIA_SCRIPT: &str = r#"(()=>{try{const e=document.querySelector('[data-rtx="@N"]');if(!e||e.tagName==='CANVAS')return '';const u=e.currentSrc||e.src||'';return /^data:image\//i.test(u)?u:''}catch(_){return ''}})()"#;
pub const RESET_SCROLL_TOP: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));window.scrollTo(0,0);for(const e of document.querySelectorAll('*')){if(e.scrollHeight>e.clientHeight+80||e.scrollWidth>e.clientWidth+120){const st=getComputedStyle(e);if(/auto|scroll|overlay/.test(st.overflowY)||/auto|scroll|overlay/.test(st.overflowX)){e.scrollTop=0;e.scrollLeft=0}}}await w(120);return 'ok'})()"#;
pub const SCROLL_STEP: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const all=[...document.querySelectorAll('*')];const k=all.filter(e=>e.scrollHeight>e.clientHeight+80&&(/auto|scroll|overlay/.test(getComputedStyle(e).overflowY)||(e.clientHeight>=innerHeight*0.35&&e.querySelectorAll('img,canvas').length>=1)));const h=all.filter(e=>{if(e.scrollWidth<=e.clientWidth+120)return false;const st=getComputedStyle(e);return /auto|scroll|overlay/.test(st.overflowX)||/\bx\b/.test(st.scrollSnapType||'')||e.getAttribute('dir')==='rtl'});const snap=()=>Math.round(scrollY)+':'+k.map(e=>Math.round(e.scrollTop)).join()+':'+h.map(e=>Math.round(e.scrollLeft)).join();const before=snap();const stepWin=Math.max(300,Math.round(innerHeight*0.8));scrollBy(0,stepWin);window.dispatchEvent(new Event('scroll'));k.forEach(e=>{const st=Math.max(300,Math.round(e.clientHeight*0.8));e.scrollTop=Math.min(e.scrollHeight,e.scrollTop+st);e.dispatchEvent(new Event('scroll'))});h.forEach(e=>{const st=getComputedStyle(e);const rtl=st.direction==='rtl'||e.getAttribute('dir')==='rtl';const dx=Math.max(300,Math.round(e.clientWidth*0.85));e.scrollLeft=rtl?(e.scrollLeft-dx):(e.scrollLeft+dx);e.dispatchEvent(new Event('scroll'))});await w(180);return before===snap()?'end':'moved'})()"#;
pub const STEP_PAGE_RTL: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const snap=()=>[...document.querySelectorAll('*')].filter(e=>e.scrollWidth>e.clientWidth+120).map(e=>Math.round(e.scrollLeft)).join()+':'+document.querySelectorAll('canvas,img').length;const before=snap();const ev={key:'ArrowLeft',code:'ArrowLeft',keyCode:37,which:37,bubbles:true,cancelable:true};document.dispatchEvent(new KeyboardEvent('keydown',ev));await w(140);if(snap()===before){const nodes=[...document.querySelectorAll('canvas,img,div,section')].filter(e=>{const r=e.getBoundingClientRect();return r.width>=200&&r.height>=200&&(e.tagName==='CANVAS'||/^(blob|data):/i.test(e.currentSrc||e.src||'')||/url\(["']?(?:blob:|data:image\/(?!svg))/i.test(getComputedStyle(e).backgroundImage||''))});nodes.sort((a,b)=>{const ra=a.getBoundingClientRect(),rb=b.getBoundingClientRect();return rb.width*rb.height-ra.width*ra.height});const c=nodes[0];const r=c?c.getBoundingClientRect():{left:0,top:0,width:innerWidth,height:innerHeight};const x=Math.max(8,Math.round(r.left+r.width*0.12));const y=Math.round(r.top+r.height*0.5);const t=document.elementFromPoint(x,y)||c||document.body;if(t){t.dispatchEvent(new MouseEvent('click',{bubbles:true,cancelable:true,clientX:x,clientY:y}))}}await w(220);return 'ok'})()"#;
pub const STEP_PAGE_LTR: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const snap=()=>[...document.querySelectorAll('*')].filter(e=>e.scrollWidth>e.clientWidth+120).map(e=>Math.round(e.scrollLeft)).join()+':'+document.querySelectorAll('canvas,img').length;const before=snap();const ev={key:'ArrowRight',code:'ArrowRight',keyCode:39,which:39,bubbles:true,cancelable:true};document.dispatchEvent(new KeyboardEvent('keydown',ev));await w(140);if(snap()===before){const nodes=[...document.querySelectorAll('canvas,img,div,section')].filter(e=>{const r=e.getBoundingClientRect();return r.width>=200&&r.height>=200&&(e.tagName==='CANVAS'||/^(blob|data):/i.test(e.currentSrc||e.src||'')||/url\(["']?(?:blob:|data:image\/(?!svg))/i.test(getComputedStyle(e).backgroundImage||''))});nodes.sort((a,b)=>{const ra=a.getBoundingClientRect(),rb=b.getBoundingClientRect();return rb.width*rb.height-ra.width*ra.height});const c=nodes[0];const r=c?c.getBoundingClientRect():{left:0,top:0,width:innerWidth,height:innerHeight};const x=Math.min(innerWidth-8,Math.round(r.left+r.width*0.88));const y=Math.round(r.top+r.height*0.5);const t=document.elementFromPoint(x,y)||c||document.body;if(t){t.dispatchEvent(new MouseEvent('click',{bubbles:true,cancelable:true,clientX:x,clientY:y}))}}await w(220);return 'ok'})()"#;
pub const FETCH_IMG_B64: &str = r#"(async()=>{const rd=async r=>{if(!r.ok)return '';const b=await r.blob();return await new Promise(res=>{const f=new FileReader();f.onloadend=()=>res(typeof f.result==='string'?f.result:'');f.onerror=()=>res('');f.readAsDataURL(b)})};const ft=async(u,o)=>{const ac=typeof AbortController==='function'?new AbortController():null;const tm=ac?setTimeout(()=>ac.abort(),4000):0;try{return await fetch(u,ac?Object.assign({},o,{signal:ac.signal}):o)}finally{if(tm)clearTimeout(tm)}};const u=@U;if(/^blob:/i.test(u)){try{return await rd(await ft(u,{}))}catch(_){return ''}}try{return await rd(await ft(u,{credentials:'include'}))}catch(_){try{return await rd(await ft(u,{credentials:'omit'}))}catch(__){return 'ERR:CORS'}}})()"#;
pub const FETCH_IMGS_B64_BATCH: &str = r#"(async()=>{const rd=async r=>{if(!r.ok)return '';const b=await r.blob();return await new Promise(res=>{const f=new FileReader();f.onloadend=()=>res(typeof f.result==='string'?f.result:'');f.onerror=()=>res('');f.readAsDataURL(b)})};const ft=async(u,o)=>{const ac=typeof AbortController==='function'?new AbortController():null;const tm=ac?setTimeout(()=>ac.abort(),4000):0;try{return await fetch(u,ac?Object.assign({},o,{signal:ac.signal}):o)}finally{if(tm)clearTimeout(tm)}};const one=async u=>{if(/^blob:/i.test(u)){try{return await rd(await ft(u,{}))}catch(_){return ''}}try{return await rd(await ft(u,{credentials:'include'}))}catch(_){try{return await rd(await ft(u,{credentials:'omit'}))}catch(__){return 'ERR:CORS'}}};const urls=@US;const res=await Promise.all(urls.map(one));return JSON.stringify(res)})()"#;
pub const COLLECT_CAPTURED_JSON: &str = r#"(()=>{try{const a=Array.isArray(window.__rtmagaCapJson)?window.__rtmagaCapJson:[];return JSON.stringify(a)}catch(_){return '[]'}})()"#;
pub const DETECT_CANVAS_SIGNALS: &str = r#"(()=>{let cv=0,bl=0;for(const c of document.querySelectorAll('canvas')){const st=getComputedStyle(c);if(st.display==='none'||st.visibility==='hidden'||parseFloat(st.opacity||'1')<=0.01)continue;const r=c.getBoundingClientRect();if(r.width>=16&&r.height>=16&&Math.max(c.width||0,r.width||0)>=200&&Math.max(c.height||0,r.height||0)>=200)cv++}for(const i of document.querySelectorAll('img')){const u=i.currentSrc||i.src||'';if(/^(blob|data:image\/)/i.test(u)){const r=i.getBoundingClientRect();if(Math.max(i.naturalWidth||0,r.width||0)>=200&&Math.max(i.naturalHeight||0,r.height||0)>=200)bl++}}const bgRx=/url\(\s*["']?(?:blob:|data:image\/(?!svg))/i;for(const e of document.querySelectorAll('div,section,figure,li')){const st=getComputedStyle(e);if(st.display==='none'||st.visibility==='hidden'||parseFloat(st.opacity||'1')<=0.01)continue;if(!bgRx.test(st.backgroundImage||''))continue;const r=e.getBoundingClientRect();if(r.width>=200&&r.height>=200)bl++}return cv+'\t'+bl})()"#;
pub const WAIT_SERIES_SPA: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const chRx=/(?:chapter|chap|ch\.?\s*\d|episode|ep\.?\s*\d|stories\/|viewer\/|第\s*\d|話|话|화|chương|ตอน)/i;let last=0,stable=0;for(let i=0;i<18;i++){const anchors=[...document.querySelectorAll('a[href]')];let chHits=0;for(const a of anchors){const h=a.getAttribute('href')||'';const t=(a.textContent||'').trim();if(chRx.test(h)||chRx.test(t))chHits++}const cap=Array.isArray(window.__rtmagaCapJson)?window.__rtmagaCapJson.length:0;const n=anchors.length+chHits*25+cap*100;if((chHits>=3||(i>=3&&chHits>=1)||(i>=6&&cap>=1))&&n===last){stable++;if(stable>=1)return 'ready'}else{stable=0;last=n}await w(100)}return 'done'})()"#;
pub const WAIT_UPDATE_SPA: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const chRx=/(?:chapter|chap|ch\.?\s*\d|episode|ep\.?\s*\d|stories\/|viewer\/|第\s*\d|話|话|화|chương|ตอน)/i;let last=0,stable=0;for(let i=0;i<14;i++){const anchors=[...document.querySelectorAll('a[href]')];let chHits=0;for(const a of anchors){const h=a.getAttribute('href')||'';const t=(a.textContent||'').trim();if(chRx.test(h)||chRx.test(t))chHits++}const cap=Array.isArray(window.__rtmagaCapJson)?window.__rtmagaCapJson.length:0;const n=anchors.length+chHits*25+cap*100;if((chHits>=1||cap>=1)&&(i===0||n===last)){stable++;if(i===0||stable>=1)return 'ready'}else{stable=0;last=n}await w(100)}return 'done'})()"#;
pub const UPDATE_WEBVIEW_SNAPSHOT_JS: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const chRx=/(?:chapter|chap|ch\.?\s*\d|episode|ep\.?\s*\d|stories\/|viewer\/|第\s*\d|話|话|화|chương|ตอน)/i;let last=0,stable=0;for(let i=0;i<14;i++){const anchors=document.querySelectorAll('a[href]');let chHits=0;for(let j=0;j<anchors.length;j++){const a=anchors[j];const h=a.getAttribute('href')||'';const t=(a.textContent||'').trim();if(chRx.test(h)||chRx.test(t))chHits++}const cap=Array.isArray(window.__rtmagaCapJson)?window.__rtmagaCapJson.length:0;const n=anchors.length+chHits*25+cap*100;if((chHits>=1||cap>=1)&&(i===0||n===last)){stable++;if(i===0||stable>=1)break}else{stable=0;last=n}await w(100)}let capStr='[]';try{const a=Array.isArray(window.__rtmagaCapJson)?window.__rtmagaCapJson:[];capStr=JSON.stringify(a)}catch(_){}const dom=(document.documentElement&&document.documentElement.outerHTML)||'';return JSON.stringify({href:location.href||'',dom,cap:capStr})})()"#;
pub const EXPAND_CHAPTERS_DOM: &str = r##"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const rx=/(?:^(?:chapters?|episodes?|all\s+chapters?|all\s+episodes?|show\s+all|show\s+more|load\s+more|view\s+all|view\s+more|see\s+all|see\s+more|more\s+chapters?|more\s+episodes?|danh\s+sách\s+chương|xem\s+thêm|xem\s+tất\s+cả|tất\s+cả\s+chương|話一覧|エピソード|もっと見る|もっと読む|続きを見る|すべて見る|全て見る|すべて表示|全て表示|全話|エピソード一覧|목록|더보기|전체보기|展开|查看全部|แสดงเพิ่มเติม|ตอนทั้งหมด)$|(?:show\s+more|load\s+more|more\s+(?:chapters?|episodes?)|all\s+(?:chapters?|episodes?)|view\s+all\s+(?:chapters?|episodes?)|see\s+all\s+(?:chapters?|episodes?)|xem\s+thêm|tất\s+cả\s+chương|もっと見る|もっと読む|話をもっと見る|続きを見る|すべて見る|全て見る|すべて表示|全て表示|全\s*\d+\s*話|エピソード一覧|더보기|전체보기|展开更多|查看全部))/i;const skipBad=/(?:cover|poster|gallery|artwork|image|photo|comment|review|reply|recommend|related|similar|genre|tag|synopsis|summary|description|about|info|detail|staff|author|artist|character|news|forum|discussion|follow|bookmark|share|report|login|sign|rating|vote)/i;const chRx=/(?:chapter|chap|ch\.?\s*\d|episode|ep\.?\s*\d|stories\/|viewer\/|第\s*\d|話|话|화|chương|ตอน)/i;const countCh=()=>{let c=0;for(const a of document.querySelectorAll('a[href]')){const h=a.getAttribute('href')||'';const t=(a.textContent||'').trim();if(chRx.test(h)||chRx.test(t))c++}return c};const countState=()=>document.querySelectorAll('a[href]').length+countCh()*25+(Array.isArray(window.__rtmagaCapJson)?window.__rtmagaCapJson.length*100:0);const scrollInner=()=>{for(const box of document.querySelectorAll('div,section,ul,ol,main')){try{if(box.scrollHeight>box.clientHeight+120&&/auto|scroll|overlay/.test(getComputedStyle(box).overflowY)&&box.querySelectorAll('a[href]').length>=3){box.scrollTop=box.scrollHeight;box.dispatchEvent(new Event('scroll'))}}catch(_){}}};let totalClicked=0;const started=Date.now();for(let round=0;round<4&&Date.now()-started<2500;round++){let roundClicked=0;const before=countState();const beforeCh=countCh();scrollInner();for(const el of document.querySelectorAll('button,[role="tab"],[role="button"],a[href="#"],a[href^="javascript"],a[data-action],a[href*="/stories"],a[href*="/episodes"],a[href*="/chapters"]')){if(roundClicked>=2)break;const cls=String(el.className||'')+' '+(el.id||'');if(el.getAttribute('aria-selected')==='true'||el.getAttribute('aria-current')==='page'||el.getAttribute('aria-pressed')==='true'||/(?:^|\s)(?:is-on|is-active|active|selected)(?:\s|$)/.test(cls))continue;const t=((el.innerText||el.textContent||'')+' '+(el.getAttribute('aria-label')||'')).replace(/\s+/g,' ').trim();if(!t||t.length>56||skipBad.test(t)||skipBad.test(cls)||!rx.test(t))continue;const r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)continue;try{el.scrollIntoView({block:'center',behavior:'instant'});el.click();roundClicked++;totalClicked++;await w(280);if(beforeCh>0&&countCh()<beforeCh)return String(totalClicked)}catch(_){}}if(roundClicked===0)break;let grew=countState()>before;if(!grew){await w(180);grew=countState()>before}if(!grew&&round>=1)break}scrollInner();return String(totalClicked)})()"##;
pub const FETCH_JSON_IN_WEBVIEW: &str = r#"(async()=>{try{const r=await fetch(@U,{credentials:'include',headers:{'Accept':'application/json, text/plain, */*'}});if(!r.ok)return '';return await r.text()}catch(_){return ''}})()"#;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum UrlMangaError {
    #[error("invalid url: {0}")]
    InvalidUrl(String),
    #[error("catalog page: {0}")]
    CatalogPage(String),
    #[error("login required: {0}")]
    LoginRequired(String),
    #[error("paid content: {0}")]
    PaidContent(String),
    #[error("content protected: {0}")]
    ProtectedContent(String),
    #[error("challenge required: {url}")]
    Challenge {
        url: String,
        status: Option<u16>,
        markers: Vec<String>,
    },
    #[error("canvas protected: {url}")]
    CanvasProtected { url: String, signals: Vec<String> },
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
    async fn open_lightweight(
        &self,
        url: &str,
        user_agent: &str,
        cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        self.open(url, user_agent, cancel).await
    }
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

#[derive(Debug, Clone, Default)]
pub struct UrlMangaNetworkContext {
    pub vpn_active: bool,
    pub system_proxy_url: Option<String>,
    pub cookie_jar: Option<Arc<crate::auth_session::ScopedCookieJar>>,
    pub user_agent: Option<String>,
}

pub fn adaptive_accept_language(raw_url: &str) -> &'static str {
    let Ok(parsed) = Url::parse(raw_url) else {
        return "en-US,en;q=0.9,ja;q=0.8,zh-CN;q=0.7,vi;q=0.6";
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let path = parsed.path().to_ascii_lowercase();
    if host.ends_with(".jp")
        || path.starts_with("/ja/")
        || path.starts_with("/jp/")
        || path.contains("/ja-")
    {
        "ja-JP,ja;q=0.9,en-US;q=0.8,en;q=0.7"
    } else if host.ends_with(".tw")
        || host.ends_with(".hk")
        || path.contains("/zh-tw")
        || path.contains("/zh-hk")
    {
        "zh-TW,zh-HK;q=0.9,zh;q=0.8,en-US;q=0.7,en;q=0.6"
    } else if host.ends_with(".cn") || path.starts_with("/zh/") || path.contains("/zh-cn") {
        "zh-CN,zh;q=0.9,en-US;q=0.8,en;q=0.7"
    } else if host.ends_with(".kr") || path.starts_with("/ko/") {
        "ko-KR,ko;q=0.9,en-US;q=0.8,en;q=0.7"
    } else if host.ends_with(".vn") || path.starts_with("/vi/") {
        "vi-VN,vi;q=0.9,en-US;q=0.8,en;q=0.7"
    } else {
        "en-US,en;q=0.9,ja;q=0.8,zh-CN;q=0.7,vi;q=0.6"
    }
}

pub fn build_http_client() -> Result<Client, UrlMangaError> {
    build_http_client_with_network(
        &crate::doh::DohConfig::default(),
        &crate::http::ProxyConfig::default(),
    )
}

pub fn build_http_client_with_network(
    doh: &crate::doh::DohConfig,
    proxy: &crate::http::ProxyConfig,
) -> Result<Client, UrlMangaError> {
    build_http_client_with_context(doh, proxy, &UrlMangaNetworkContext::default())
}

pub fn build_http_client_with_context(
    doh: &crate::doh::DohConfig,
    proxy: &crate::http::ProxyConfig,
    net: &UrlMangaNetworkContext,
) -> Result<Client, UrlMangaError> {
    let clean_proxy = proxy.clone().sanitized();
    let mut default_headers = HeaderMap::new();
    default_headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("en-US,en;q=0.9,ja;q=0.8,zh-CN;q=0.7,vi;q=0.6"),
    );
    let (connect_secs, read_secs, total_secs) = if net.vpn_active {
        (8_u64, 12_u64, 22_u64)
    } else {
        (5_u64, 8_u64, 18_u64)
    };
    let effective_ua = net
        .user_agent
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(UA);
    let mut builder = Client::builder()
        .user_agent(effective_ua)
        .default_headers(default_headers)
        .redirect(reqwest::redirect::Policy::limited(10))
        .pool_idle_timeout(Duration::from_secs(45))
        .pool_max_idle_per_host(8)
        .tcp_nodelay(true)
        .tcp_keepalive(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(connect_secs))
        .read_timeout(Duration::from_secs(read_secs))
        .timeout(Duration::from_secs(total_secs));

    if let Some(jar) = net.cookie_jar.clone() {
        builder = builder.cookie_provider(jar);
    } else {
        builder = builder.cookie_store(true);
    }

    let mut using_proxy = false;
    if clean_proxy.enabled {
        match clean_proxy.default_proxy.sanitized_url() {
            Ok(proxy_url) => {
                let mut req_proxy = reqwest::Proxy::all(&proxy_url)
                    .map_err(|e| UrlMangaError::Network(e.to_string()))?;
                if let Some(user) = clean_proxy.default_proxy.username.as_deref().map(str::trim)
                    && !user.is_empty()
                {
                    req_proxy = req_proxy.basic_auth(
                        user,
                        clean_proxy.default_proxy.password.as_deref().unwrap_or(""),
                    );
                }
                builder = builder.proxy(req_proxy);
                using_proxy = true;
            }
            Err(err) if !clean_proxy.allow_direct_fallback => {
                return Err(UrlMangaError::Network(err.to_string()));
            }
            Err(_) => {}
        }
    }

    if !using_proxy
        && let Some(sys_url) = net.system_proxy_url.as_deref().map(str::trim).filter(|s| {
            s.starts_with("http://") || s.starts_with("https://") || s.starts_with("socks5")
        })
        && let Ok(sys_proxy) = reqwest::Proxy::all(sys_url)
    {
        builder = builder.proxy(sys_proxy);
        using_proxy = true;
    }

    if !using_proxy {
        builder = builder.no_proxy();
        let routing_ctx = if net.vpn_active {
            crate::doh::DohRoutingContext::SystemVpnActive
        } else {
            crate::doh::DohRoutingContext::Direct
        };
        if let Some(resolver) = crate::doh::build_doh_resolver_for_context(doh, routing_ctx)
            .map_err(|e| UrlMangaError::Network(e.to_string()))?
        {
            builder = builder.dns_resolver(resolver);
        }
    }

    builder
        .build()
        .map_err(|e| UrlMangaError::Network(e.to_string()))
}

pub fn validate_url(u: &Url, allow_local: bool) -> Result<(), UrlMangaError> {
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

pub fn strip_tracking_query(u: &mut Url) {
    let pairs: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| {
            let low = k.to_ascii_lowercase();
            !(low.starts_with("utm_")
                || matches!(
                    low.as_str(),
                    "fbclid"
                        | "gclid"
                        | "dclid"
                        | "msclkid"
                        | "yclid"
                        | "mc_cid"
                        | "mc_eid"
                        | "igshid"
                        | "si"
                        | "_ga"
                        | "_gl"
                        | "spm"
                        | "ref_src"
                        | "ref_url"
                        | "share_id"
                        | "fb_action_ids"
                        | "fb_action_types"
                ))
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if pairs.is_empty() {
        u.set_query(None);
    } else {
        let mut ser = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in pairs {
            ser.append_pair(&k, &v);
        }
        let encoded = ser.finish();
        u.set_query(Some(&encoded));
    }
}

pub fn is_protected_canvas_html(html: &str) -> bool {
    let low = html.to_ascii_lowercase();
    low.contains("protected canvas extraction is blocked")
        || low.contains("anti-extraction mechanisms")
}

pub fn clean_whitespace(s: &str) -> String {
    s.replace("\\/", "/")
        .replace("\\u002F", "/")
        .replace("\\u002f", "/")
        .replace("\\u0026", "&")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x2F;", "/")
}

pub fn resolve_relative_url(base_url_obj: &Url, raw: &str) -> Option<String> {
    let cleaned = clean_whitespace(raw.trim())
        .trim_end_matches([')', ']', '}'])
        .to_owned();
    let low = cleaned.to_ascii_lowercase();
    if low.starts_with("javascript:")
        || low.starts_with("javascript(")
        || low.contains("/javascript(")
        || low.starts_with("mailto:")
        || low.starts_with("tel:")
        || low.starts_with("data:")
    {
        return None;
    }
    let u = base_url_obj.join(&cleaned).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string())
}

pub fn is_spa_shell_html(html: &str) -> bool {
    html.contains("__NEXT_DATA__")
        || html.contains("__NUXT__")
        || html.contains("id=\"__next\"")
        || html.contains("id=\"__nuxt\"")
        || html.contains("id=\"app\"></div>")
        || html.contains("id=\"root\"></div>")
        || html.contains("{{data.")
        || (html.contains("manifest.") && html.contains("vendor."))
}

pub fn image_extension(v: &str) -> bool {
    let p = v.split(['?', '#']).next().unwrap_or("").to_lowercase();
    if p.contains(char::is_whitespace) {
        return false;
    }
    let exts = [".jpg", ".jpeg", ".png", ".webp", ".avif", ".gif", ".bmp"];
    if exts.iter().any(|e| p.ends_with(e)) {
        return true;
    }
    exts.iter().any(|e| {
        p.find(e).is_some_and(|idx| {
            let tail = &p[idx + e.len()..];
            tail == ".h"
                || (tail.len() >= 2
                    && tail.len() <= 28
                    && (tail.starts_with('!') || tail.starts_with('-'))
                    && tail[1..]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
        })
    })
}

pub fn url_shape_key(v: &str) -> bool {
    v.starts_with("http") || v.starts_with('/')
}

pub fn best_image_url(s: &str) -> Option<String> {
    let mut best_group: Option<(f32, &str)> = None;
    for p in s.split(", ") {
        let mut t = p.split_whitespace();
        let Some(u) = t.next() else { continue };
        let k = t
            .next()
            .and_then(|d| d.trim_end_matches(char::is_alphabetic).parse::<f32>().ok())
            .unwrap_or(1.0);
        if best_group.is_none_or(|x| k >= x.0) {
            best_group = Some((k, u));
        }
    }
    best_group.map(|x| x.1.to_string())
}

fn is_non_content_img_ancestor(el: scraper::ElementRef<'_>) -> bool {
    const BAD_TOKENS: &[&str] = &[
        "banner",
        "promo",
        "recommend",
        "related",
        "sidebar",
        "widget",
        "modal",
        "popup",
        "dialog",
        "qrcode",
        "qr-code",
        "avatar",
        "comment",
        "binh-luan",
        "binhluan",
        "cmt",
        "disqus",
        "giscus",
        "utterances",
        "reply",
        "replies",
        "sticker",
        "emoticon",
        "emote",
        "reaction",
        "meme",
        "shoutbox",
        "discussion",
        "fb-comments",
        "nt_comments",
        "social",
        "share",
        "advert",
        "sponsor",
        "slider",
        "carousel",
        "footer",
        "header",
        "navbar",
        "menu",
        "floating",
        "other-manga",
        "more-comic",
    ];
    for node in el.ancestors().filter_map(scraper::ElementRef::wrap) {
        let v = node.value();
        if matches!(v.name(), "header" | "nav" | "footer" | "aside") {
            return true;
        }
        if v.name() == "a" {
            let href = v.attr("href").unwrap_or("").trim();
            if !href.is_empty()
                && href != "#"
                && !href.to_ascii_lowercase().starts_with("javascript:")
                && !image_extension(href)
                && !href.contains("/s1600/")
                && !href.contains("/s0/")
                && !href.contains("googleusercontent")
            {
                return true;
            }
        }
        for attr in ["class", "id"] {
            if let Some(val) = v.attr(attr) {
                let low = val.to_ascii_lowercase();
                if BAD_TOKENS.iter().any(|tok| low.contains(tok))
                    || low
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|w| matches!(w, "ad" | "ads" | "adv" | "qr"))
                {
                    return true;
                }
            }
        }
    }
    false
}

pub fn extract_layer_html(html: &str, base_url_obj: &Url) -> Vec<String> {
    const LAZY_ATTRS: &[&str] = &[
        "data-src",
        "data-original",
        "data-lazy-src",
        "data-lazy",
        "data-url",
        "data-img",
        "data-image",
        "data-real-src",
        "data-actualsrc",
        "data-ks-lazyload",
        "data-ll-src",
        "data-page",
        "data-echo",
        "data-cdn",
        "data-src-url",
        "data-cfsrc",
    ];
    let d = Html::parse_document(html);
    let all_done = Selector::parse("*").unwrap();
    let mut result_out = Vec::new();
    for e in d.select(&all_done) {
        let v = e.value();
        if matches!(v.name(), "source" | "link" | "meta" | "a") {
            continue;
        }
        let is_image_file = matches!(v.name(), "img" | "amp-img");
        if is_non_content_img_ancestor(e) {
            continue;
        }
        if let Some(cls) = v.attr("class") {
            let low = cls.to_ascii_lowercase();
            if ["ads", "banner", "qr-code", "qrcode", "logo", "avatar"]
                .iter()
                .any(|w| low.contains(w))
            {
                continue;
            }
        }
        let mut lazy_prio: Option<(usize, String)> = None;
        let mut lazy_any: Option<String> = None;
        let (mut sr, mut primary_host): (Option<String>, Option<String>) = (None, None);
        for (k, g) in v.attrs() {
            let g = g.trim();
            if g.is_empty() || g.starts_with("data:image/svg") {
                continue;
            }
            if k.contains("error")
                || k.contains("fallback")
                || k.contains("placeholder")
                || k.contains("retries")
                || k.starts_with("on")
            {
                continue;
            }
            if k.contains("srcset") {
                sr = sr.or_else(|| best_image_url(g));
            } else if k == "src" {
                if image_extension(g) || (is_image_file && url_shape_key(g)) {
                    primary_host = Some(g.to_string());
                }
            } else if let Some(rank) = LAZY_ATTRS.iter().position(|a| *a == k) {
                if (image_extension(g) || (is_image_file && url_shape_key(g)))
                    && lazy_prio.as_ref().is_none_or(|(best, _)| rank < *best)
                {
                    lazy_prio = Some((rank, g.to_string()));
                }
            } else if image_extension(g) {
                lazy_any = lazy_any.or_else(|| Some(g.to_string()));
            }
        }
        let chosen = lazy_prio
            .map(|x| x.1)
            .or(lazy_any)
            .or(sr)
            .or(primary_host)
            .and_then(|u| resolve_relative_url(base_url_obj, &u));
        result_out.extend(chosen);
    }
    result_out
}

fn collect_non_content_urls(html: &str, base_url_obj: &Url) -> HashSet<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("*").unwrap();
    let mut excluded = HashSet::new();
    for el in doc.select(&sel) {
        if !is_non_content_img_ancestor(el) {
            continue;
        }
        for (_, val) in el.value().attrs() {
            if let Some(u) = resolve_relative_url(base_url_obj, val.trim()) {
                excluded.insert(u);
            }
        }
    }
    excluded
}

pub fn extract_layer_raw(t: &str, base_url_obj: &Url) -> Vec<String> {
    let excluded = collect_non_content_urls(t, base_url_obj);
    let comment_script_re = Regex::new(
        r#"(?is)<script[^>]*>[^<]*(?:__comments__|comment(?:s|_list|list|box|s_data)|disqus)[^<]*</script>"#,
    )
    .unwrap();
    let stripped = comment_script_re.replace_all(t, " ");
    let re = Regex::new(
        r#"(?i)["'(]([^"'()\s<>]+?\.(?:jpe?g|png|webp|avif|gif)(?:![A-Za-z0-9._-]{1,24}|-[A-Za-z0-9._-]{2,24}|\.h)?(?:\?[^"'()\s<>]*)?)["')]"#,
    )
    .unwrap();
    re.captures_iter(&clean_whitespace(&stripped))
        .filter_map(|c| resolve_relative_url(base_url_obj, &c[1]))
        .filter(|u| !is_junk_url(u, false) && !excluded.contains(u))
        .collect()
}

pub fn file_stem_prefix(u: &Url) -> String {
    let p: Vec<&str> = u.host_str().unwrap_or("").split('.').collect();
    p[p.len().saturating_sub(2)..].join(".")
}

fn is_ignored_script_bundle(u: &Url) -> bool {
    let p = u.path().to_ascii_lowercase();
    if !p.ends_with(".js") && !p.ends_with(".mjs") {
        return false;
    }
    [
        "/_next/",
        "/_nuxt/",
        "/static/chunks/",
        "/chunks/",
        "/vendor",
        "/runtime",
        "/polyfill",
        "/jquery",
        "/webpack",
        "/bundle",
        "/analytics",
        "/gtag",
        "/wp-includes/",
        "/wp-content/themes/",
        "/wp-content/plugins/",
        "/common.",
        "/main.",
        "/app.",
        "/index.",
        ".min.js",
    ]
    .iter()
    .any(|pat| p.contains(pat))
}

pub async fn extract_layer_linked(
    c: &Client,
    html: &str,
    base_url_obj: &Url,
    cancel: &CancellationToken,
) -> Vec<String> {
    let url_list: Vec<Url> = {
        let d = Html::parse_document(html);
        let sel = Selector::parse(
            "iframe[src], script[src], link[rel=amphtml], link[type*=json], link[as=fetch]",
        )
        .unwrap();
        let mut found_any = HashSet::new();
        d.select(&sel)
            .filter_map(|e| {
                base_url_obj
                    .join(e.value().attr("src").or(e.value().attr("href"))?)
                    .ok()
            })
            .filter(|u| {
                file_stem_prefix(u) == file_stem_prefix(base_url_obj)
                    && !is_ignored_script_bundle(u)
                    && found_any.insert(u.to_string())
            })
            .take(4)
            .collect()
    };
    if url_list.is_empty() || cancel.is_cancelled() {
        return Vec::new();
    }
    let mut set = tokio::task::JoinSet::new();
    for (idx, u) in url_list.into_iter().enumerate() {
        let c_ref = c.clone();
        let rf = base_url_obj.as_str().to_owned();
        let tok = cancel.clone();
        set.spawn(async move {
            let text_opt = tokio::time::timeout(
                Duration::from_millis(2_500),
                fetch_html(&c_ref, u.as_str(), &rf, &tok),
            )
            .await
            .ok()
            .and_then(Result::ok);
            (idx, u, text_opt)
        });
    }
    let mut fetched: Vec<(usize, Url, String)> = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok((idx, u, Some(t))) = joined {
            fetched.push((idx, u, t));
        }
    }
    fetched.sort_by_key(|(idx, _, _)| *idx);
    let mut out = Vec::new();
    for (_, u, t) in fetched {
        out.extend(extract_layer_html(&t, &u));
        out.extend(extract_layer_raw(&t, &u));
    }
    out
}

fn is_gif_url(u: &str) -> bool {
    if let Ok(p) = Url::parse(u) {
        return p.path().to_ascii_lowercase().ends_with(".gif");
    }
    u.split(['?', '#'])
        .next()
        .is_some_and(|s| s.to_ascii_lowercase().ends_with(".gif"))
}

pub fn is_junk_url(u: &str, cover_data: bool) -> bool {
    let low = u.to_lowercase();
    if !cover_data {
        let path_part = low.split(['?', '#']).next().unwrap_or(&low);
        if path_part.split('/').any(|seg| {
            matches!(
                seg,
                "covers" | "posters" | "book-covers" | "series-covers" | "manga-covers"
            )
        }) {
            return true;
        }
    }
    low.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| JUNK_TOKENS.contains(&t) && !(cover_data && t.starts_with("thumb")))
}

pub fn url_dir_path(u: &str) -> String {
    let Ok(p) = Url::parse(u) else {
        return String::new();
    };
    format!(
        "{}{}",
        p.host_str().unwrap_or(""),
        p.path().rsplit_once('/').map_or("", |x| x.0)
    )
}

pub fn filename_pattern(u: &str) -> String {
    let Ok(p) = Url::parse(u) else {
        return String::new();
    };
    let display_name = p.path().rsplit('/').next().unwrap_or("");
    format!(
        "{}{}",
        p.host_str().unwrap_or(""),
        Regex::new("[A-Za-z0-9]+")
            .unwrap()
            .replace_all(display_name, "x")
    )
}

pub fn domain_pattern(u: &str) -> String {
    let Ok(p) = Url::parse(u) else {
        return String::new();
    };
    let display_name = p.path().rsplit('/').next().unwrap_or("");
    format!(
        "{}{}",
        file_stem_prefix(&p),
        Regex::new("[A-Za-z0-9]+")
            .unwrap()
            .replace_all(display_name, "x")
    )
}

fn group_image_urls(
    url_list: &[String],
    group_key: fn(&str) -> String,
    sx: bool,
) -> Vec<Vec<String>> {
    let mut g: Vec<(String, Vec<String>)> = Vec::new();
    for u in url_list {
        let k = group_key(u);
        match g.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1.push(u.clone()),
            None => g.push((k, vec![u.clone()])),
        }
    }
    let mut result_out: Vec<Vec<String>> = g.into_iter().map(|x| x.1).collect();
    if sx {
        result_out.sort_by_key(|x| std::cmp::Reverse(x.len()));
    }
    result_out
}

fn group_chapter_number(g: &[String]) -> Option<f64> {
    let mut it = g.iter().map(|u| {
        Url::parse(u).ok().and_then(|p| {
            extract_chapter_number_str(&percent_decode_str(p.path()).decode_utf8_lossy())
        })
    });
    let a = it.next()??;
    it.all(|x| x == Some(a)).then_some(a)
}

pub fn select_image_groups(
    url_list: Vec<String>,
    current_chap_num: Option<f64>,
    slot_position: bool,
) -> Vec<Vec<String>> {
    let mut found_any = HashSet::new();
    let url_list: Vec<String> = url_list
        .into_iter()
        .filter(|u| !is_junk_url(u, false) && found_any.insert(u.clone()))
        .collect();
    let static_dirs: HashSet<String> = url_list
        .iter()
        .filter(|u| !is_gif_url(u))
        .map(|u| url_dir_path(u))
        .collect();
    let static_count = url_list.iter().filter(|u| !is_gif_url(u)).count();
    let url_list: Vec<String> = if static_count >= MIN_PAGE_COUNT {
        url_list
            .into_iter()
            .filter(|u| !is_gif_url(u) || static_dirs.contains(&url_dir_path(u)))
            .collect()
    } else {
        url_list
    };
    let mut result_out = group_image_urls(&url_list, url_dir_path, !slot_position);
    result_out.extend(group_image_urls(
        &url_list,
        filename_pattern,
        !slot_position,
    ));
    result_out.extend(group_image_urls(&url_list, domain_pattern, !slot_position));
    let mut already_seen = HashSet::new();
    result_out.retain(|g| g.len() >= MIN_PAGE_COUNT && already_seen.insert(g.clone()));
    result_out
        .sort_by_key(|g| current_chap_num.is_none() || group_chapter_number(g) != current_chap_num);
    result_out.truncate(4);
    result_out
}

fn decode_html_bytes(bytes: &[u8], ct_charset: Option<&str>, host: &str) -> String {
    if let Some(label) = ct_charset
        && let Some(enc) = encoding_rs::Encoding::for_label(label.as_bytes())
    {
        return enc.decode(bytes).0.into_owned();
    }
    let start_idx = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase();
    if let Some(label) = start_idx.split("charset=").nth(1).and_then(|x| {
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

pub fn check_access_block(html: &str, final_url: &Url) -> Option<UrlMangaError> {
    check_access_block_for_request(None, None, final_url, final_url, html)
}

pub fn check_access_block_without_content(
    initial_url: &Url,
    final_url: &Url,
    html: &str,
) -> Option<UrlMangaError> {
    check_access_block_with_presence(
        None,
        None,
        initial_url,
        final_url,
        html,
        crate::auth_session::ContentPresence::Missing,
    )
}

pub fn check_access_block_for_request(
    status: Option<u16>,
    cf_mitigated_header: Option<&str>,
    initial_url: &Url,
    final_url: &Url,
    html: &str,
) -> Option<UrlMangaError> {
    let content = if has_rendered_manga_content(html, final_url) {
        crate::auth_session::ContentPresence::Present
    } else {
        crate::auth_session::ContentPresence::Missing
    };
    check_access_block_with_presence(
        status,
        cf_mitigated_header,
        initial_url,
        final_url,
        html,
        content,
    )
}

fn check_access_block_with_presence(
    status: Option<u16>,
    cf_mitigated_header: Option<&str>,
    initial_url: &Url,
    final_url: &Url,
    html: &str,
    content: crate::auth_session::ContentPresence,
) -> Option<UrlMangaError> {
    if is_protected_canvas_html(html) {
        return Some(UrlMangaError::ProtectedContent(final_url.to_string()));
    }
    match crate::auth_session::detect_login_requirement(
        status,
        cf_mitigated_header,
        initial_url,
        final_url,
        html,
        content,
    ) {
        crate::auth_session::LoginDetectionResult::LoginRequired { url, .. } => {
            Some(UrlMangaError::LoginRequired(url))
        }
        crate::auth_session::LoginDetectionResult::PaidContent { url } => {
            Some(UrlMangaError::PaidContent(url))
        }
        crate::auth_session::LoginDetectionResult::CaptchaChallenge {
            url,
            status,
            markers,
        } => Some(UrlMangaError::Challenge {
            url,
            status,
            markers,
        }),
        crate::auth_session::LoginDetectionResult::None => None,
    }
}

fn format_error_chain(err: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur = err.source();
    while let Some(src) = cur {
        parts.push(src.to_string());
        cur = src.source();
    }
    parts.join(": ")
}

pub fn has_rendered_manga_content(html: &str, base_url_obj: &Url) -> bool {
    if !select_image_groups(extract_layer_html(html, base_url_obj), None, false).is_empty()
        || !select_image_groups(extract_layer_raw(html, base_url_obj), None, false).is_empty()
    {
        return true;
    }
    if meta::is_viewer_or_chapter_url(base_url_obj) {
        return false;
    }
    let doc = Html::parse_document(html);
    !meta::extract_chapter_list(&doc, base_url_obj).is_empty()
        || !meta::chapter_from_option(&doc, base_url_obj).is_empty()
}

pub async fn fetch_html(
    c: &Client,
    u: &str,
    rf: &str,
    cancel: &CancellationToken,
) -> Result<String, UrlMangaError> {
    fetch_html_with_url(c, u, rf, cancel).await.map(|(h, _)| h)
}

pub async fn fetch_html_with_url(
    c: &Client,
    u: &str,
    rf: &str,
    cancel: &CancellationToken,
) -> Result<(String, Url), UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    let accept_lang = adaptive_accept_language(u);
    let parsed_initial = Url::parse(u).ok();
    let mut req = c
        .get(u)
        .header(REFERER, rf)
        .header(
            ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .header(ACCEPT_LANGUAGE, accept_lang);
    if let Some(ref init_u) = parsed_initial {
        if let Some(ua) = crate::auth_session::current_task_auth_user_agent(init_u) {
            req = req.header(USER_AGENT, ua);
        }
        if let Some(token) = crate::auth_session::current_task_bearer_token(init_u) {
            req = req.header(AUTHORIZATION, format!("Bearer {token}"));
        }
    }
    let r = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        res = req.send() => res.map_err(|e| UrlMangaError::Network(format_error_chain(&e)))?,
    };
    let status = r.status();
    let cf_mitigated = r
        .headers()
        .get("cf-mitigated")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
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
        res = r.bytes() => res.map_err(|e| UrlMangaError::Network(format_error_chain(&e)))?,
    };
    let host = final_url.host_str().unwrap_or("");
    let html = decode_html_bytes(&bytes, ct_charset.as_deref(), host);
    let init_ref = parsed_initial.as_ref().unwrap_or(&final_url);
    if let Some(gate) = check_access_block_for_request(
        Some(status.as_u16()),
        cf_mitigated.as_deref(),
        init_ref,
        &final_url,
        &html,
    ) {
        return Err(gate);
    }
    if !status.is_success() {
        return Err(UrlMangaError::Network(format!(
            "HTTP {} for {}",
            status.as_u16(),
            final_url
        )));
    }
    Ok((html, final_url))
}

#[derive(Debug)]
#[non_exhaustive]
pub enum ByteFetch {
    Ok(Vec<u8>),
    HttpError(u16),
    TransportError(String),
    Cancelled,
}

fn strip_url_fragment(raw: &str) -> String {
    Url::parse(raw).map_or_else(
        |_| raw.split('#').next().unwrap_or(raw).to_owned(),
        |mut p| {
            p.set_fragment(None);
            p.to_string()
        },
    )
}

pub async fn fetch_bytes_outcome(
    c: &Client,
    u: &str,
    tc: &str,
    cancel: &CancellationToken,
) -> ByteFetch {
    let hint = AtomicUsize::new(0);
    fetch_bytes_outcome_with_hint(c, u, tc, cancel, &hint).await
}

async fn fetch_bytes_outcome_with_hint(
    c: &Client,
    u: &str,
    tc: &str,
    cancel: &CancellationToken,
    preferred_ref_mode: &AtomicUsize,
) -> ByteFetch {
    if cancel.is_cancelled() {
        return ByteFetch::Cancelled;
    }
    if let Some(d) = u.strip_prefix("data:") {
        return match d.split_once(',').and_then(|(_, b64)| B64.decode(b64).ok()) {
            Some(bytes) => ByteFetch::Ok(bytes),
            None => ByteFetch::HttpError(400),
        };
    }
    let clean_tc = strip_url_fragment(tc);
    let origin = Url::parse(&clean_tc)
        .ok()
        .map(|p| format!("{}/", p.origin().ascii_serialization()));
    let mut modes: Vec<(usize, Option<String>)> = vec![(0, Some(clean_tc.clone()))];
    if let Some(orig) = origin
        && orig != clean_tc
    {
        modes.push((1, Some(orig)));
    }
    modes.push((2, None));
    let pref = preferred_ref_mode.load(Ordering::Relaxed);
    if let Some(pos) = modes.iter().position(|(id, _)| *id == pref)
        && pos > 0
    {
        let favored = modes.remove(pos);
        modes.insert(0, favored);
    }
    let mut last_http: Option<u16> = None;
    let mut last_transport: Option<String> = None;
    for (i, (mode_id, r)) in modes.iter().enumerate() {
        if cancel.is_cancelled() {
            return ByteFetch::Cancelled;
        }
        let mut q = c
            .get(u)
            .header(ACCEPT, "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
            .timeout(Duration::from_secs(6));
        if let Ok(parsed_img) = Url::parse(u)
            && let Some(ua) = crate::auth_session::current_task_auth_user_agent(&parsed_img)
        {
            q = q.header(USER_AGENT, ua);
        }
        if let Some(r) = r {
            q = q.header(REFERER, r.as_str());
        }
        let resp = tokio::select! {
            biased;
            () = cancel.cancelled() => return ByteFetch::Cancelled,
            res = q.send() => res,
        };
        match resp {
            Ok(r) if r.status().is_success() => {
                let body = tokio::select! {
                    biased;
                    () = cancel.cancelled() => return ByteFetch::Cancelled,
                    res = r.bytes() => res,
                };
                match body {
                    Ok(b) => {
                        preferred_ref_mode.store(*mode_id, Ordering::Relaxed);
                        return ByteFetch::Ok(b.to_vec());
                    }
                    Err(e) => last_transport = Some(e.to_string()),
                }
            }
            Ok(r) => {
                let code = r.status().as_u16();
                last_http = Some(code);
                if matches!(code, 404 | 410) {
                    return ByteFetch::HttpError(code);
                }
            }
            Err(e) => {
                last_transport = Some(e.to_string());
            }
        }
        if i + 1 < modes.len() {
            let delay = Duration::from_millis(100 * (u64::try_from(i).unwrap_or(0) + 1));
            tokio::select! {
                biased;
                () = cancel.cancelled() => return ByteFetch::Cancelled,
                () = tokio::time::sleep(delay) => {}
            }
        }
    }
    if let Some(err) = last_transport {
        ByteFetch::TransportError(err)
    } else if let Some(code) = last_http {
        ByteFetch::HttpError(code)
    } else {
        ByteFetch::TransportError("image fetch failed".to_owned())
    }
}

pub async fn fetch_bytes(
    c: &Client,
    u: &str,
    tc: &str,
    cancel: &CancellationToken,
) -> Option<Vec<u8>> {
    match fetch_bytes_outcome(c, u, tc, cancel).await {
        ByteFetch::Ok(b) => Some(b),
        ByteFetch::HttpError(_) | ByteFetch::TransportError(_) | ByteFetch::Cancelled => None,
    }
}

pub async fn fetch_image_bytes(
    c: &Client,
    url_list: &[String],
    tc: &str,
    cancel: &CancellationToken,
) -> Vec<Option<Vec<u8>>> {
    let sem = Arc::new(Semaphore::new(8));
    let ref_hint = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(url_list.len());
    for u in url_list {
        let sem_ref = Arc::clone(&sem);
        let hint_ref = Arc::clone(&ref_hint);
        let c_ref = c.clone();
        let u_owned = u.clone();
        let tc_owned = tc.to_owned();
        let cancel_ref = cancel.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem_ref.acquire().await else {
                return None;
            };
            match fetch_bytes_outcome_with_hint(&c_ref, &u_owned, &tc_owned, &cancel_ref, &hint_ref)
                .await
            {
                ByteFetch::Ok(b) => Some(b),
                ByteFetch::HttpError(_) | ByteFetch::TransportError(_) | ByteFetch::Cancelled => {
                    None
                }
            }
        }));
    }
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        out.push(h.await.ok().flatten());
    }
    out
}

pub fn detect_image_extension(b: &[u8]) -> Option<&'static str> {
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

pub fn is_promo_card_size(w: usize, h: usize) -> bool {
    h > 0 && h <= 540 && w.saturating_mul(10) > h.saturating_mul(14)
}

fn is_promo_card_batch(dims: &[(usize, usize)]) -> bool {
    if dims.len() < MIN_PAGE_COUNT {
        return false;
    }
    let promo = dims
        .iter()
        .filter(|&&(w, h)| is_promo_card_size(w, h))
        .count();
    promo.saturating_mul(5) >= dims.len().saturating_mul(4)
}

#[derive(Debug)]
enum SlotOutcome {
    Saved(usize, usize),
    FilteredOut,
    DecodeFailed,
    HttpError(u16),
    TransportError(String),
    IoError(String),
    Cancelled,
}

fn looks_like_html_or_text(b: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&b[..b.len().min(256)]).to_ascii_lowercase();
    let trimmed = head.trim_start();
    trimmed.starts_with("<!doctype")
        || trimmed.starts_with("<html")
        || trimmed.starts_with("<svg")
        || trimmed.starts_with("<?xml")
        || trimmed.starts_with('{')
}

pub async fn download_and_save_pages(
    c: &Client,
    url_list: &[String],
    tc: &str,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
) -> Result<usize, UrlMangaError> {
    download_and_save_min(c, url_list, tc, dir, cancel, on_img, MIN_PAGE_COUNT).await
}

pub async fn download_and_save_min(
    c: &Client,
    url_list: &[String],
    tc: &str,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    min_pages: usize,
) -> Result<usize, UrlMangaError> {
    download_and_save_stats(c, url_list, tc, dir, cancel, on_img, min_pages)
        .await
        .map(|(saved, _)| saved)
}

#[expect(
    clippy::too_many_lines,
    reason = "bounded concurrent slot downloader with immediate cancellation and strict partial-failure detection"
)]
pub async fn download_and_save_stats(
    c: &Client,
    url_list: &[String],
    tc: &str,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    min_pages: usize,
) -> Result<(usize, usize), UrlMangaError> {
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    if url_list.len() < min_pages {
        return Ok((0, 0));
    }
    fs::create_dir_all(dir).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    let total = url_list.len();
    let sem = Arc::new(Semaphore::new(8));
    let ref_hint = Arc::new(AtomicUsize::new(0));
    let local_abort = CancellationToken::new();
    let mut done_count = 0_usize;
    let mut set = tokio::task::JoinSet::new();

    for (idx, u) in url_list.iter().enumerate() {
        if find_existing_slot(dir, idx).is_some() {
            done_count += 1;
            if let Some(cb) = on_img {
                cb(done_count, total);
            }
            continue;
        }
        let sem_ref = Arc::clone(&sem);
        let hint_ref = Arc::clone(&ref_hint);
        let c_ref = c.clone();
        let u_owned = u.clone();
        let tc_owned = tc.to_owned();
        let dir_owned = dir.to_path_buf();
        let cancel_ref = cancel.clone();
        let abort_ref = local_abort.clone();
        set.spawn(async move {
            let permit = tokio::select! {
                biased;
                () = cancel_ref.cancelled() => return SlotOutcome::Cancelled,
                () = abort_ref.cancelled() => return SlotOutcome::Cancelled,
                p = sem_ref.acquire() => match p {
                    Ok(p) => p,
                    Err(_) => return SlotOutcome::Cancelled,
                },
            };
            let _permit = permit;
            if cancel_ref.is_cancelled() || abort_ref.is_cancelled() {
                return SlotOutcome::Cancelled;
            }
            let fetch = tokio::select! {
                biased;
                () = cancel_ref.cancelled() => ByteFetch::Cancelled,
                () = abort_ref.cancelled() => ByteFetch::Cancelled,
                res = fetch_bytes_outcome_with_hint(&c_ref, &u_owned, &tc_owned, &cancel_ref, &hint_ref) => res,
            };
            let b = match fetch {
                ByteFetch::Ok(b) => b,
                ByteFetch::HttpError(code) => return SlotOutcome::HttpError(code),
                ByteFetch::TransportError(msg) => return SlotOutcome::TransportError(msg),
                ByteFetch::Cancelled => return SlotOutcome::Cancelled,
            };
            let Some(ext) = detect_image_extension(&b) else {
                if b.len() >= 1024 && !looks_like_html_or_text(&b) {
                    return SlotOutcome::DecodeFailed;
                }
                return SlotOutcome::FilteredOut;
            };
            let (w, h) =
                imagesize::blob_size(&b).map_or((usize::MAX, usize::MAX), |s| (s.width, s.height));
            if w < 300 || h < 300 {
                return SlotOutcome::FilteredOut;
            }
            let tmp = dir_owned.join(format!(".slot_{idx:04}.{ext}.tmp"));
            let dst = dir_owned.join(format!(".slot_{idx:04}.{ext}"));
            match fs::write(&tmp, &b).and_then(|()| fs::rename(&tmp, &dst)) {
                Ok(()) => SlotOutcome::Saved(w, h),
                Err(e) => {
                    let _ = fs::remove_file(&tmp);
                    SlotOutcome::IoError(e.to_string())
                }
            }
        });
    }

    let mut transport_errors = 0_usize;
    let mut http_errors = 0_usize;
    let mut decode_failed = 0_usize;
    let mut saved_dims: Vec<(usize, usize)> = Vec::new();
    let mut last_transport_err = String::new();
    let mut last_http_code = 0_u16;

    loop {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                local_abort.cancel();
                set.abort_all();
                while set.join_next().await.is_some() {}
                cleanup_slots(dir);
                return Err(UrlMangaError::Cancelled);
            }
            res = set.join_next() => res,
        };
        let Some(res) = next else {
            break;
        };
        done_count += 1;
        if let Some(cb) = on_img {
            cb(done_count, total);
        }
        if let Ok(outcome) = res {
            match outcome {
                SlotOutcome::Saved(w, h) => {
                    if w != usize::MAX && h != usize::MAX {
                        saved_dims.push((w, h));
                    }
                }
                SlotOutcome::FilteredOut | SlotOutcome::Cancelled => {}
                SlotOutcome::DecodeFailed => {
                    decode_failed += 1;
                }
                SlotOutcome::TransportError(msg) => {
                    transport_errors += 1;
                    last_transport_err = msg;
                    if transport_errors >= 2 {
                        local_abort.cancel();
                        set.abort_all();
                        while set.join_next().await.is_some() {}
                        cleanup_slots(dir);
                        return Err(UrlMangaError::Network(last_transport_err));
                    }
                }
                SlotOutcome::HttpError(code) => {
                    http_errors += 1;
                    last_http_code = code;
                }
                SlotOutcome::IoError(msg) => {
                    local_abort.cancel();
                    set.abort_all();
                    while set.join_next().await.is_some() {}
                    cleanup_slots(dir);
                    return Err(UrlMangaError::Io(msg));
                }
            }
        }
    }

    if cancel.is_cancelled() {
        cleanup_slots(dir);
        return Err(UrlMangaError::Cancelled);
    }
    if transport_errors > 0 {
        cleanup_slots(dir);
        return Err(UrlMangaError::Network(last_transport_err));
    }
    let mut valid_slots = Vec::new();
    for idx in 0..total {
        if let Some((path, ext)) = find_existing_slot(dir, idx) {
            valid_slots.push((path, ext));
        }
    }
    if http_errors > 0 && http_errors.saturating_mul(5) > total {
        cleanup_slots(dir);
        if valid_slots.is_empty() {
            return Ok((0, decode_failed));
        }
        return Err(UrlMangaError::Network(format!(
            "chapter image download incomplete: {http_errors}/{total} pages returned HTTP {last_http_code}"
        )));
    }
    if valid_slots.len() < min_pages || is_promo_card_batch(&saved_dims) {
        cleanup_slots(dir);
        return Ok((0, decode_failed));
    }
    for (i, (slot_path, ext)) in valid_slots.iter().enumerate() {
        let final_path = dir.join(format!("{:03}.{ext}", i + 1));
        fs::rename(slot_path, &final_path).map_err(|e| UrlMangaError::Io(e.to_string()))?;
    }
    cleanup_slots(dir);
    Ok((valid_slots.len(), decode_failed))
}

fn find_existing_exp_slot(dir: &Path, idx: usize) -> Option<(PathBuf, String)> {
    let prefix = format!(".exp_{idx:04}.");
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

fn cleanup_exp_slots(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(".exp_") {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "downloads baseline pages then isolates expansion image failures so baseline stays intact"
)]
pub async fn download_and_save_with_expansion(
    c: &Client,
    baseline_urls: &[String],
    expansion_urls: &[String],
    tc: &str,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    min_baseline_pages: usize,
) -> Result<(usize, usize, usize), UrlMangaError> {
    if expansion_urls.is_empty() {
        let (saved, dec_fail) = download_and_save_stats(
            c,
            baseline_urls,
            tc,
            dir,
            cancel,
            on_img,
            min_baseline_pages,
        )
        .await?;
        return Ok((saved, dec_fail, 0));
    }

    let total_all = baseline_urls.len().saturating_add(expansion_urls.len());
    let base_cb = |done: usize, _sub_total: usize| {
        if let Some(cb) = on_img {
            cb(done, total_all);
        }
    };
    let base_cb_dyn: &(dyn Fn(usize, usize) + Send + Sync) = &base_cb;
    let (base_saved, base_dec_fail) = download_and_save_stats(
        c,
        baseline_urls,
        tc,
        dir,
        cancel,
        on_img.map(|_| base_cb_dyn),
        min_baseline_pages,
    )
    .await?;

    if base_saved < min_baseline_pages {
        return Ok((0, base_dec_fail, 0));
    }

    let sem = Arc::new(Semaphore::new(4));
    let mut set = tokio::task::JoinSet::new();
    for (idx, u) in expansion_urls.iter().enumerate() {
        let sem_ref = Arc::clone(&sem);
        let c_ref = c.clone();
        let u_owned = u.clone();
        let tc_owned = tc.to_owned();
        let dir_owned = dir.to_path_buf();
        let cancel_ref = cancel.clone();
        set.spawn(async move {
            let permit = tokio::select! {
                biased;
                () = cancel_ref.cancelled() => return SlotOutcome::Cancelled,
                p = sem_ref.acquire() => match p {
                    Ok(p) => p,
                    Err(_) => return SlotOutcome::Cancelled,
                },
            };
            let _permit = permit;
            if cancel_ref.is_cancelled() {
                return SlotOutcome::Cancelled;
            }
            let fetch = tokio::select! {
                biased;
                () = cancel_ref.cancelled() => ByteFetch::Cancelled,
                res = fetch_bytes_outcome(&c_ref, &u_owned, &tc_owned, &cancel_ref) => res,
            };
            let b = match fetch {
                ByteFetch::Ok(b) => b,
                ByteFetch::HttpError(code) => return SlotOutcome::HttpError(code),
                ByteFetch::TransportError(msg) => return SlotOutcome::TransportError(msg),
                ByteFetch::Cancelled => return SlotOutcome::Cancelled,
            };
            let Some(ext) = detect_image_extension(&b) else {
                return SlotOutcome::DecodeFailed;
            };
            let (w, h) =
                imagesize::blob_size(&b).map_or((usize::MAX, usize::MAX), |s| (s.width, s.height));
            if w < 64 || h < 64 {
                return SlotOutcome::FilteredOut;
            }
            let tmp = dir_owned.join(format!(".exp_{idx:04}.{ext}.tmp"));
            let dst = dir_owned.join(format!(".exp_{idx:04}.{ext}"));
            match fs::write(&tmp, &b).and_then(|()| fs::rename(&tmp, &dst)) {
                Ok(()) => SlotOutcome::Saved(w, h),
                Err(e) => {
                    let _ = fs::remove_file(&tmp);
                    SlotOutcome::IoError(e.to_string())
                }
            }
        });
    }

    let mut exp_done = 0_usize;
    let mut failed_expansion_images = 0_usize;
    loop {
        let next = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                set.abort_all();
                while set.join_next().await.is_some() {}
                cleanup_exp_slots(dir);
                return Err(UrlMangaError::Cancelled);
            }
            res = set.join_next() => res,
        };
        let Some(res) = next else {
            break;
        };
        exp_done += 1;
        if let Some(cb) = on_img {
            cb(baseline_urls.len().saturating_add(exp_done), total_all);
        }
        match res {
            Ok(SlotOutcome::Saved(_, _)) => {}
            Ok(SlotOutcome::Cancelled) => {
                cleanup_exp_slots(dir);
                return Err(UrlMangaError::Cancelled);
            }
            Ok(
                SlotOutcome::FilteredOut
                | SlotOutcome::DecodeFailed
                | SlotOutcome::HttpError(_)
                | SlotOutcome::TransportError(_)
                | SlotOutcome::IoError(_),
            )
            | Err(_) => {
                failed_expansion_images += 1;
            }
        }
    }

    if cancel.is_cancelled() {
        cleanup_exp_slots(dir);
        return Err(UrlMangaError::Cancelled);
    }

    let mut exp_saved = 0_usize;
    for idx in 0..expansion_urls.len() {
        if let Some((slot_path, ext)) = find_existing_exp_slot(dir, idx) {
            let final_path = dir.join(format!("{:03}.{ext}", base_saved + exp_saved + 1));
            fs::rename(&slot_path, &final_path).map_err(|e| UrlMangaError::Io(e.to_string()))?;
            exp_saved += 1;
        }
    }
    cleanup_exp_slots(dir);
    Ok((
        base_saved + exp_saved,
        base_dec_fail,
        failed_expansion_images,
    ))
}

#[derive(Default)]
struct CorsGuard {
    failures: std::collections::HashMap<String, usize>,
    succeeded: HashSet<String>,
}

fn record_webview_fetch_result(
    results: &mut [Option<String>],
    guard: &mut CorsGuard,
    idx: usize,
    host: String,
    data_url: String,
) {
    if data_url.starts_with("data:image/") {
        if !host.is_empty() {
            guard.succeeded.insert(host.clone());
            guard.failures.remove(&host);
        }
        results[idx] = Some(data_url);
    } else if data_url == "ERR:CORS" && !host.is_empty() {
        *guard.failures.entry(host).or_insert(0) += 1;
    }
}

async fn capture_webview_images(
    tab: &dyn WebViewTab,
    urls: &[String],
    rtx_map: &[(String, String)],
    cancel: &CancellationToken,
    guard: &mut CorsGuard,
) -> Vec<String> {
    const MAX_CONSECUTIVE_CORS_PER_HOST: usize = 3;
    const CAPTURE_WALL_BUDGET_SECS: u64 = 10;
    const BATCH_SIZE: usize = 4;
    let started = std::time::Instant::now();
    let mut results: Vec<Option<String>> = vec![None; urls.len()];
    let mut pending_fetch: Vec<(usize, String, String)> = Vec::new();
    for (idx, u) in urls.iter().enumerate() {
        if cancel.is_cancelled()
            || started.elapsed() >= std::time::Duration::from_secs(CAPTURE_WALL_BUDGET_SECS)
        {
            break;
        }
        if let Some((_, rtx_idx)) = rtx_map.iter().find(|(url_item, _)| url_item == u)
            && let Ok(data_url) = tab
                .eval_str(&EXTRACT_MEDIA_SCRIPT.replace("@N", rtx_idx), cancel)
                .await
            && data_url.starts_with("data:image/")
        {
            results[idx] = Some(data_url);
            continue;
        }
        let host = Url::parse(u)
            .ok()
            .and_then(|p| p.host_str().map(str::to_ascii_lowercase))
            .unwrap_or_default();
        pending_fetch.push((idx, u.clone(), host));
    }
    let mut cursor = 0_usize;
    while cursor < pending_fetch.len() {
        if cancel.is_cancelled()
            || started.elapsed() >= std::time::Duration::from_secs(CAPTURE_WALL_BUDGET_SECS)
        {
            break;
        }
        let item = &pending_fetch[cursor];
        let host = &item.2;
        if !host.is_empty()
            && !guard.succeeded.contains(host)
            && guard.failures.get(host).copied().unwrap_or(0) >= MAX_CONSECUTIVE_CORS_PER_HOST
        {
            cursor += 1;
            continue;
        }
        if host.is_empty() || !guard.succeeded.contains(host) {
            let (idx, u, h) = item.clone();
            cursor += 1;
            if let Ok(quoted) = serde_json::to_string(&u)
                && let Ok(data_url) = tab
                    .eval_str(&FETCH_IMG_B64.replace("@U", &quoted), cancel)
                    .await
            {
                record_webview_fetch_result(&mut results, guard, idx, h, data_url);
            }
            continue;
        }
        let mut batch: Vec<(usize, String, String)> = Vec::with_capacity(BATCH_SIZE);
        while cursor < pending_fetch.len() && batch.len() < BATCH_SIZE {
            let next_item = &pending_fetch[cursor];
            if !next_item.2.is_empty() && !guard.succeeded.contains(&next_item.2) {
                break;
            }
            batch.push(next_item.clone());
            cursor += 1;
        }
        let batch_urls: Vec<&str> = batch.iter().map(|(_, u, _)| u.as_str()).collect();
        let Ok(quoted_arr) = serde_json::to_string(&batch_urls) else {
            continue;
        };
        let Ok(raw_json) = tab
            .eval_str(&FETCH_IMGS_B64_BATCH.replace("@US", &quoted_arr), cancel)
            .await
        else {
            continue;
        };
        let Ok(vals) = serde_json::from_str::<Vec<String>>(&raw_json) else {
            if raw_json.trim() == "ERR:CORS" {
                for (_, _, h) in batch {
                    if !h.is_empty() {
                        *guard.failures.entry(h).or_insert(0) += 1;
                    }
                }
            }
            continue;
        };
        for ((idx, _, h), data_url) in batch.into_iter().zip(vals) {
            record_webview_fetch_result(&mut results, guard, idx, h, data_url);
        }
    }
    results.into_iter().flatten().collect()
}

async fn extract_media_row(
    tab: &dyn WebViewTab,
    idx: &str,
    media_url: &str,
    cancel: &CancellationToken,
) -> Result<Option<String>, UrlMangaError> {
    if media_url.starts_with("data:image/") {
        return Ok(Some(media_url.to_owned()));
    }
    if media_url.starts_with("blob:")
        && let Ok(quoted) = serde_json::to_string(media_url)
        && let Ok(data_url) = tab
            .eval_str(&FETCH_IMG_B64.replace("@U", &quoted), cancel)
            .await
        && data_url.starts_with("data:image/")
    {
        return Ok(Some(data_url));
    }
    let Ok(d) = tab
        .eval_str(&EXTRACT_MEDIA_SCRIPT.replace("@N", idx), cancel)
        .await
    else {
        return Ok(None);
    };
    if d.starts_with("ERR:") {
        let low = d.to_ascii_lowercase();
        if low.contains("protected canvas")
            || low.contains("securityerror")
            || low.contains("tainted")
        {
            return Err(UrlMangaError::ProtectedContent(String::new()));
        }
    }
    Ok(d.starts_with("data:image/").then_some(d))
}

fn merge_media_dom_order(prev_order: &[String], current_dom: &[String]) -> Vec<String> {
    let current_set: HashSet<&str> = current_dom.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(prev_order.len().max(current_dom.len()));
    let mut seen: HashSet<&str> = HashSet::new();
    for u in prev_order {
        if !current_set.contains(u.as_str()) && seen.insert(u.as_str()) {
            out.push(u.clone());
        }
    }
    for u in current_dom {
        if seen.insert(u.as_str()) {
            out.push(u.clone());
        }
    }
    out
}

fn assemble_collected_media(
    media_order: &[String],
    media_data: &std::collections::HashMap<String, String>,
    raw_media: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let sig = |s: &str| -> String {
        let len = s.len();
        let head = &s[..len.min(96)];
        let mid_start = len / 2;
        let mid = &s[mid_start..len.min(mid_start + 96)];
        let tail = &s[len.saturating_sub(96)..];
        format!("{len}:{head}:{mid}:{tail}")
    };
    for u in media_order {
        if let Some(d) = media_data.get(u)
            && seen.insert(sig(d))
        {
            out.push(d.clone());
        }
    }
    for d in raw_media {
        if seen.insert(sig(d)) {
            out.push(d.clone());
        }
    }
    out
}

async fn scroll_and_collect_html_media(
    tab: &dyn WebViewTab,
    initial_raw: Vec<String>,
    media_order: &mut Vec<String>,
    media_data: &mut std::collections::HashMap<String, String>,
    cancel: &CancellationToken,
) -> Result<Vec<String>, UrlMangaError> {
    let mut raw_media = Vec::new();
    let mut seen_raw: HashSet<String> = HashSet::new();
    let sig = |s: &str| -> String {
        let len = s.len();
        let head = &s[..len.min(96)];
        let mid_start = len / 2;
        let mid = &s[mid_start..len.min(mid_start + 96)];
        let tail = &s[len.saturating_sub(96)..];
        format!("{len}:{head}:{mid}:{tail}")
    };
    for d in initial_raw {
        if seen_raw.insert(sig(&d)) {
            raw_media.push(d);
        }
    }
    let _ = tab.eval_async(RESET_SCROLL_TOP, cancel).await;
    let started = std::time::Instant::now();
    let mut no_move_or_new = 0_usize;
    for _ in 0..40 {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }
        if started.elapsed() >= Duration::from_secs(12) {
            break;
        }
        let Ok(s) = tab.eval_str(COLLECT_IMGS_SCRIPT, cancel).await else {
            break;
        };
        let mut added = false;
        let mut current_dom_urls: Vec<String> = Vec::new();
        for l in s.lines() {
            let m: Vec<&str> = l.splitn(4, '\t').collect();
            if m.len() != 4 || m[0] != "d" || m[3].is_empty() {
                continue;
            }
            let is_media_url = m[3].starts_with("blob:") || m[3].starts_with("data:image/");
            if is_media_url {
                current_dom_urls.push(m[3].to_owned());
                if media_data.contains_key(m[3]) {
                    continue;
                }
            }
            if let Some(d) = extract_media_row(tab, m[1], m[3], cancel).await? {
                if is_media_url {
                    media_data.insert(m[3].to_owned(), d);
                    added = true;
                } else if seen_raw.insert(sig(&d)) {
                    raw_media.push(d);
                    added = true;
                }
            }
        }
        if !current_dom_urls.is_empty() {
            *media_order = merge_media_dom_order(media_order, &current_dom_urls);
        }
        let moved = tab.eval_str(SCROLL_STEP, cancel).await.unwrap_or_default();
        let has_media_urls = !media_data.is_empty();
        if added {
            no_move_or_new = 0;
        } else if moved == "end" && !has_media_urls {
            no_move_or_new += 2;
        } else {
            no_move_or_new += 1;
            if has_media_urls {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
                    () = tokio::time::sleep(Duration::from_millis(220)) => {}
                }
            }
        }
        let total_collected = media_data.len() + raw_media.len();
        let stall_limit = if has_media_urls { 6 } else { 3 };
        if no_move_or_new >= stall_limit || total_collected >= 120 {
            break;
        }
    }
    Ok(assemble_collected_media(
        media_order,
        media_data,
        &raw_media,
    ))
}

async fn step_paged_html_media(
    tab: &dyn WebViewTab,
    initial_raw: Vec<String>,
    media_order: &mut Vec<String>,
    media_data: &mut std::collections::HashMap<String, String>,
    cancel: &CancellationToken,
) -> Result<Vec<String>, UrlMangaError> {
    let mut raw_media = Vec::new();
    let mut seen_raw: HashSet<String> = HashSet::new();
    let sig = |s: &str| -> String {
        let len = s.len();
        let head = &s[..len.min(96)];
        let mid_start = len / 2;
        let mid = &s[mid_start..len.min(mid_start + 96)];
        let tail = &s[len.saturating_sub(96)..];
        format!("{len}:{head}:{mid}:{tail}")
    };
    for d in initial_raw {
        if seen_raw.insert(sig(&d)) {
            raw_media.push(d);
        }
    }
    let started = std::time::Instant::now();
    for script in [STEP_PAGE_RTL, STEP_PAGE_LTR] {
        let mut stale = 0_usize;
        let mut gained_any = false;
        while media_data.len() + raw_media.len() < 120
            && stale < 3
            && started.elapsed() < Duration::from_secs(10)
        {
            if cancel.is_cancelled() {
                return Err(UrlMangaError::Cancelled);
            }
            let _ = tab.eval_async(script, cancel).await;
            let Ok(s) = tab.eval_str(COLLECT_IMGS_SCRIPT, cancel).await else {
                break;
            };
            let mut added = false;
            let mut current_dom_urls: Vec<String> = Vec::new();
            for l in s.lines() {
                let m: Vec<&str> = l.splitn(4, '\t').collect();
                if m.len() != 4 || m[0] != "d" || m[3].is_empty() {
                    continue;
                }
                let is_media_url = m[3].starts_with("blob:") || m[3].starts_with("data:image/");
                if is_media_url {
                    current_dom_urls.push(m[3].to_owned());
                    if media_data.contains_key(m[3]) {
                        continue;
                    }
                }
                if let Some(d) = extract_media_row(tab, m[1], m[3], cancel).await? {
                    if is_media_url {
                        media_data.insert(m[3].to_owned(), d);
                        added = true;
                        gained_any = true;
                    } else if seen_raw.insert(sig(&d)) {
                        raw_media.push(d);
                        added = true;
                        gained_any = true;
                    }
                }
            }
            if !current_dom_urls.is_empty() {
                *media_order = merge_media_dom_order(media_order, &current_dom_urls);
            }
            if added {
                stale = 0;
            } else {
                stale += 1;
            }
        }
        if gained_any {
            break;
        }
    }
    Ok(assemble_collected_media(
        media_order,
        media_data,
        &raw_media,
    ))
}

fn is_same_chapter_paged_path(base_path: &str, cur_path: &str) -> bool {
    let b = base_path.trim_end_matches('/');
    let c = cur_path.trim_end_matches('/');
    if c == b {
        return true;
    }
    let Some(rest) = c.strip_prefix(b) else {
        return false;
    };
    let tail = rest
        .strip_prefix("-p")
        .or_else(|| rest.strip_prefix("_p"))
        .or_else(|| rest.strip_prefix("/p"))
        .or_else(|| rest.strip_prefix('-'))
        .or_else(|| rest.strip_prefix('_'))
        .or_else(|| rest.strip_prefix('/'));
    tail.is_some_and(|t| !t.is_empty() && t.chars().all(|ch| ch.is_ascii_digit()))
}

async fn step_paged_images(
    tab: &dyn WebViewTab,
    initial: Vec<String>,
    url: &str,
    cancel: &CancellationToken,
) -> Result<Vec<String>, UrlMangaError> {
    let has_trigger = tab
        .eval_str(HAS_PAGED_IMG_TRIGGER, cancel)
        .await
        .ok()
        .is_some_and(|v| v.trim() == "1");
    if !has_trigger {
        return Ok(initial);
    }
    let mut base_path = Url::parse(url)
        .map(|u| u.path().to_owned())
        .unwrap_or_default();
    let mut collected = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Ok(state) = tab.eval_str(READ_MAIN_IMG_STATE, cancel).await
        && let Some((live_path, main_u)) = state.split_once('\t')
    {
        if !live_path.is_empty() {
            live_path.clone_into(&mut base_path);
        }
        let u = main_u.trim();
        if !u.is_empty() && !is_junk_url(u, false) && seen.insert(u.to_owned()) {
            collected.push(u.to_owned());
        }
    }
    if collected.is_empty() {
        for u in initial {
            if seen.insert(u.clone()) {
                collected.push(u);
                break;
            }
        }
    }
    let started = std::time::Instant::now();
    let mut stale = 0_usize;
    while collected.len() < 120 && stale < 2 && started.elapsed() < Duration::from_secs(12) {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }
        let prev = collected.last().cloned().unwrap_or_default();
        let Ok(click_res) = tab.eval_str(CLICK_PAGED_IMG_NEXT, cancel).await else {
            break;
        };
        if click_res.trim() != "CLICKED" {
            break;
        }
        let mut gained = false;
        let mut left_chapter = false;
        for poll_i in 0..16 {
            let wait_ms = if poll_i < 6 { 50 } else { 80 };
            tokio::select! {
                biased;
                () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
                () = tokio::time::sleep(Duration::from_millis(wait_ms)) => {}
            }
            let Ok(img_reply) = tab.eval_str(READ_MAIN_IMG_STATE, cancel).await else {
                continue;
            };
            let Some((cur_path, main_u)) = img_reply.split_once('\t') else {
                continue;
            };
            if !cur_path.is_empty() && !is_same_chapter_paged_path(&base_path, cur_path) {
                left_chapter = true;
                break;
            }
            let u = main_u.trim();
            if !u.is_empty() && u != prev && !is_junk_url(u, false) && seen.insert(u.to_owned()) {
                collected.push(u.to_owned());
                gained = true;
                break;
            }
        }
        if left_chapter {
            break;
        }
        if gained {
            stale = 0;
        } else {
            stale += 1;
        }
    }
    Ok(collected)
}

fn split_path_ext(path: &str) -> (&str, &str) {
    let fname = path.rsplit('/').next().unwrap_or(path);
    if let Some(dot) = fname.rfind('.') {
        let ext_len = fname.len() - dot;
        let ext = &path[path.len() - ext_len..];
        if ext.len() <= 6 && ext[1..].chars().all(|c| c.is_ascii_alphanumeric()) {
            return (&path[..path.len() - ext_len], ext);
        }
    }
    (path, "")
}

pub fn find_next_subpage_url(html: &str, cur_url: &Url) -> Option<String> {
    let cur_path = cur_url.path();
    let (cur_stem, cur_ext) = split_path_ext(cur_path);
    let expected_suffix_2 = format!("{cur_stem}_2{cur_ext}");
    let expected_dash_2 = format!("{cur_stem}-2{cur_ext}");
    let expected_inc = cur_stem
        .rsplit_once('_')
        .and_then(|(prefix, num_s)| {
            let n: u32 = num_s.parse().ok()?;
            ((2..100).contains(&n)).then(|| format!("{prefix}_{}{cur_ext}", n + 1))
        })
        .or_else(|| {
            cur_stem.rsplit_once('-').and_then(|(prefix, num_s)| {
                let n: u32 = num_s.parse().ok()?;
                ((2..100).contains(&n)).then(|| format!("{prefix}-{}{cur_ext}", n + 1))
            })
        });
    let cur_part_q = cur_url.query_pairs().find_map(|(k, v)| {
        matches!(k.as_ref(), "part_id" | "page" | "p")
            .then(|| v.parse::<u32>().ok().map(|n| (k.into_owned(), n)))
            .flatten()
    });
    let cur_chap = extract_chapter_number_str(&percent_decode_str(cur_path).decode_utf8_lossy());
    let doc = Html::parse_document(html);
    let sel = Selector::parse("a[href]").unwrap();
    for el in doc.select(&sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        let Some(u_str) = resolve_relative_url(cur_url, href) else {
            continue;
        };
        let Ok(cand) = Url::parse(&u_str) else {
            continue;
        };
        let same_site = file_stem_prefix(&cand) == file_stem_prefix(cur_url);
        let cp = cand.path();
        let exact_subpath =
            cp == expected_suffix_2 || cp == expected_dash_2 || expected_inc.as_deref() == Some(cp);
        if (!same_site && !exact_subpath)
            || (cand.path() == cur_url.path() && cand.query() == cur_url.query())
        {
            continue;
        }
        let text = el
            .text()
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        if [
            "下一章",
            "下一话",
            "下一話",
            "下章",
            "下一回",
            "下一集",
            "next chapter",
            "next episode",
        ]
        .iter()
        .any(|k| text.contains(k))
        {
            continue;
        }
        if exact_subpath {
            return Some(u_str);
        }
        if cp == cur_path {
            let next_part_ok = cand.query_pairs().any(|(k, v)| {
                let Ok(n) = v.parse::<u32>() else {
                    return false;
                };
                match &cur_part_q {
                    Some((ck, cn)) => k.as_ref() == ck.as_str() && n == cn + 1,
                    None => matches!(k.as_ref(), "part_id" | "page" | "p") && n == 2,
                }
            });
            if next_part_ok {
                return Some(u_str);
            }
        }
        let looks_next_page_label = ["下一页", "下一頁", "next page", "下一张", "下一張"]
            .iter()
            .any(|k| text.contains(k));
        if looks_next_page_label {
            let cand_chap = extract_chapter_number_str(&percent_decode_str(cp).decode_utf8_lossy());
            let same_chapter = match (cur_chap, cand_chap) {
                (Some(a), Some(b)) => (a - b).abs() < 0.001,
                _ => cp.starts_with(cur_stem),
            };
            if same_chapter && cp.starts_with(cur_stem.rsplit_once('/').map_or("", |x| x.0)) {
                return Some(u_str);
            }
        }
    }
    None
}

async fn collect_subpage_images_webview(
    first_url: &str,
    first_dom: &str,
    initial_imgs: Vec<String>,
    web: &dyn WebViewBridge,
    user_agent: &str,
    current_chap_num: Option<f64>,
    cancel: &CancellationToken,
) -> Result<Vec<String>, UrlMangaError> {
    let Ok(mut cur_u) = Url::parse(first_url) else {
        return Ok(initial_imgs);
    };
    let mut next_opt = find_next_subpage_url(first_dom, &cur_u);
    if next_opt.is_none() {
        return Ok(initial_imgs);
    }
    let mut all = Vec::new();
    let mut seen_imgs: HashSet<String> = HashSet::new();
    for img in initial_imgs {
        if seen_imgs.insert(img.clone()) {
            all.push(img);
        }
    }
    let mut visited_pages: HashSet<String> = HashSet::new();
    visited_pages.insert(cur_u.as_str().trim_end_matches('/').to_owned());
    let started = std::time::Instant::now();
    for _ in 0..5 {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }
        if started.elapsed() >= Duration::from_secs(10) {
            break;
        }
        let Some(next_str) = next_opt.take() else {
            break;
        };
        let norm = next_str.trim_end_matches('/').to_owned();
        if !visited_pages.insert(norm) {
            break;
        }
        let Ok(next_parsed) = Url::parse(&next_str) else {
            break;
        };
        let Ok(sub_tab) = web.open(&next_str, user_agent, cancel).await else {
            break;
        };
        let _ = sub_tab.eval_async(WAIT_SPA, cancel).await;
        let _ = sub_tab.eval_async(SCROLL_SCRIPT, cancel).await;
        let collected_raw = sub_tab
            .eval_str(COLLECT_IMGS_SCRIPT, cancel)
            .await
            .unwrap_or_default();
        let sub_dom = sub_tab.html(cancel).await.unwrap_or_default();
        let sub_live = sub_tab
            .eval_str("location.href", cancel)
            .await
            .ok()
            .and_then(|s| Url::parse(&s).ok())
            .unwrap_or(next_parsed);
        sub_tab.close().await;
        let mut entry_item: Vec<Vec<&str>> = collected_raw
            .lines()
            .map(|l| l.splitn(4, '\t').collect::<Vec<_>>())
            .filter(|m| m.len() == 4 && m[0] == "u")
            .collect();
        let is_empty_canvas = |m: &Vec<&str>| m[2].parse::<f64>().unwrap_or(0.0);
        let max_count = entry_item.iter().map(is_empty_canvas).fold(0.0, f64::max);
        entry_item.retain(|m| is_empty_canvas(m) >= 0.55 * max_count);
        let url_list: Vec<String> = entry_item.into_iter().map(|m| m[3].to_string()).collect();
        let groups = select_image_groups(url_list.clone(), current_chap_num, true);
        let picked = groups.into_iter().next().unwrap_or(url_list);
        let mut added_any = false;
        for u in picked {
            if !is_junk_url(&u, false) && seen_imgs.insert(u.clone()) {
                all.push(u);
                added_any = true;
            }
        }
        if !added_any {
            break;
        }
        cur_u = sub_live;
        next_opt = find_next_subpage_url(&sub_dom, &cur_u);
    }
    Ok(all)
}

fn extract_images_from_captured_json(raw_json: &str, base: &Url) -> Vec<String> {
    let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(raw_json) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        if let Some(body) = entry.get("body").and_then(serde_json::Value::as_str) {
            out.extend(extract_layer_raw(body, base));
        }
    }
    out
}

pub fn detect_webview_net_error(raw_href: &str, dom: &str) -> Option<String> {
    const NET_ERR_TOKENS: &[&str] = &[
        "ERR_CONNECTION_RESET",
        "ERR_CONNECTION_CLOSED",
        "ERR_CONNECTION_ABORTED",
        "ERR_CONNECTION_REFUSED",
        "ERR_EMPTY_RESPONSE",
        "ERR_SSL_PROTOCOL_ERROR",
        "ERR_NAME_NOT_RESOLVED",
        "ERR_ADDRESS_UNREACHABLE",
        "ERR_TUNNEL_CONNECTION_FAILED",
        "ERR_INTERNET_DISCONNECTED",
        "ERR_NETWORK_CHANGED",
        "ERR_TIMED_OUT",
    ];
    let href_low = raw_href.trim().to_ascii_lowercase();
    let is_chrome_err = href_low.starts_with("chrome-error://");
    if is_chrome_err || dom.len() < 16_000 {
        for token in NET_ERR_TOKENS {
            if dom.contains(token) {
                return Some(format!("webview {token}"));
            }
        }
    }
    if is_chrome_err {
        return Some("ERR_CONNECTION_RESET webview chrome-error".to_owned());
    }
    None
}

async fn probe_webview_initial_dom_with_wait(
    tab: &dyn WebViewTab,
    fallback_url: &str,
    wait_script: &str,
    cancel: &CancellationToken,
) -> Result<(String, String), UrlMangaError> {
    let _ = tab.eval_async(wait_script, cancel).await;
    let initial_dom = tab.html(cancel).await.unwrap_or_default();
    let raw_href = tab
        .eval_str("location.href", cancel)
        .await
        .unwrap_or_default();
    if let Some(net_err) = detect_webview_net_error(&raw_href, &initial_dom) {
        return Err(UrlMangaError::Network(net_err));
    }
    let live_url = if raw_href.starts_with("http://") || raw_href.starts_with("https://") {
        strip_url_fragment(&raw_href)
    } else {
        fallback_url.to_owned()
    };
    let has_content = Url::parse(&live_url)
        .ok()
        .is_some_and(|u| has_rendered_manga_content(&initial_dom, &u));
    let markers = failure::detect_challenge_markers(None, None, &initial_dom, has_content);
    if !markers.is_empty() {
        return Err(UrlMangaError::Challenge {
            url: live_url,
            status: None,
            markers,
        });
    }
    Ok((initial_dom, live_url))
}

async fn probe_webview_initial_dom(
    tab: &dyn WebViewTab,
    fallback_url: &str,
    cancel: &CancellationToken,
) -> Result<(String, String), UrlMangaError> {
    probe_webview_initial_dom_with_wait(tab, fallback_url, WAIT_SPA, cancel).await
}

pub async fn extract_layer_web(
    url: &str,
    web: &dyn WebViewBridge,
    c: &Client,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    current_chap_num: Option<f64>,
) -> Result<Option<(usize, Vec<String>, String)>, UrlMangaError> {
    extract_layer_web_with_ua(url, web, c, dir, cancel, on_img, current_chap_num, UA).await
}

#[expect(
    clippy::too_many_arguments,
    reason = "delegates to policy-aware webview extractor"
)]
pub async fn extract_layer_web_with_ua(
    url: &str,
    web: &dyn WebViewBridge,
    c: &Client,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    current_chap_num: Option<f64>,
    user_agent: &str,
) -> Result<Option<(usize, Vec<String>, String)>, UrlMangaError> {
    extract_layer_web_with_policy(
        url,
        web,
        c,
        dir,
        cancel,
        on_img,
        current_chap_num,
        user_agent,
        crate::engine_tune::CanvasReadPolicy::AskUser,
    )
    .await
}

#[expect(
    clippy::too_many_arguments,
    reason = "preserves existing signature while delegating to domain-rule-aware Layer 3 extractor"
)]
pub async fn extract_layer_web_with_policy(
    url: &str,
    web: &dyn WebViewBridge,
    c: &Client,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    current_chap_num: Option<f64>,
    user_agent: &str,
    canvas_policy: crate::engine_tune::CanvasReadPolicy,
) -> Result<Option<(usize, Vec<String>, String)>, UrlMangaError> {
    extract_layer_web_with_rule(
        url,
        web,
        c,
        dir,
        cancel,
        on_img,
        current_chap_num,
        user_agent,
        canvas_policy,
        None,
    )
    .await
    .map(|opt| opt.map(|(n, urls, dom, _)| (n, urls, dom)))
}

#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "handles SPA wait, HTML/CSS extraction, domain rule tuning, network capture, challenge detection, and non-adapting canvas gating"
)]
pub async fn extract_layer_web_with_rule(
    url: &str,
    web: &dyn WebViewBridge,
    c: &Client,
    dir: &Path,
    cancel: &CancellationToken,
    on_img: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    current_chap_num: Option<f64>,
    user_agent: &str,
    canvas_policy: crate::engine_tune::CanvasReadPolicy,
    domain_rule: Option<&crate::engine_tune::DomainEngineRule>,
) -> Result<Option<(usize, Vec<String>, String, usize)>, UrlMangaError> {
    if !web.available() {
        return Ok(None);
    }
    let mut cors_guard = CorsGuard::default();
    let tab = match web.open(url, user_agent, cancel).await {
        Ok(t) => t,
        Err(msg)
            if msg.contains("WEBVIEW_UNAVAILABLE")
                || msg.contains("net_error")
                || failure::is_reset_error_text(&msg)
                || failure::is_timeout_error_text(&msg)
                || failure::is_offline_error_text(&msg) =>
        {
            return Err(UrlMangaError::Network(msg));
        }
        Err(_) => return Ok(None),
    };
    let (initial_dom, final_url) = match probe_webview_initial_dom(tab.as_ref(), url, cancel).await
    {
        Ok(pair) => pair,
        Err(e) => {
            tab.close().await;
            return Err(e);
        }
    };
    if let Ok(parsed_u) = Url::parse(&final_url) {
        let init_u = Url::parse(url).unwrap_or_else(|_| parsed_u.clone());
        if let Some(gate) =
            check_access_block_for_request(None, None, &init_u, &parsed_u, &initial_dom)
        {
            tab.close().await;
            return Err(gate);
        }
    }
    let mut result = Ok(None);
    let mut signals = failure::CanvasSignals::default();
    let current_chap_num = match current_chap_num {
        Some(h) => Some(h),
        None => chapter_number_from_doc(&Html::parse_document(&initial_dom)),
    };
    let mut tried_scroll_switch = false;
    let extract_started = std::time::Instant::now();
    for round in 0..2 {
        if cancel.is_cancelled() {
            result = Err(UrlMangaError::Cancelled);
            break;
        }
        if round > 0 && extract_started.elapsed() >= Duration::from_secs(14) {
            break;
        }
        let skip_scroll = if round == 0 {
            let (cv_cnt, blob_cnt) = tab
                .eval_str(DETECT_CANVAS_SIGNALS, cancel)
                .await
                .ok()
                .and_then(|s| {
                    s.trim().split_once('\t').map(|(c, b)| {
                        (
                            c.parse::<usize>().unwrap_or(0),
                            b.parse::<usize>().unwrap_or(0),
                        )
                    })
                })
                .unwrap_or((0, 0));
            if cv_cnt > 0 || blob_cnt > 0 {
                true
            } else {
                tab.eval_str(HAS_PAGED_IMG_TRIGGER, cancel)
                    .await
                    .ok()
                    .is_some_and(|v| v.trim() == "1")
            }
        } else {
            false
        };
        if !skip_scroll {
            let _ = tab.eval_async(SCROLL_SCRIPT, cancel).await;
            if cancel.is_cancelled() {
                result = Err(UrlMangaError::Cancelled);
                break;
            }
        }
        let Ok(s) = tab.eval_str(COLLECT_IMGS_SCRIPT, cancel).await else {
            if cancel.is_cancelled() {
                result = Err(UrlMangaError::Cancelled);
                break;
            }
            continue;
        };
        let is_empty_canvas = |m: &Vec<&str>| m[2].parse::<f64>().unwrap_or(0.0);
        let all_rows: Vec<Vec<&str>> = s
            .lines()
            .map(|l| l.splitn(4, '\t').collect::<Vec<_>>())
            .filter(|m| m.len() == 4)
            .collect();

        let mut canvas_item: Vec<Vec<&str>> =
            all_rows.iter().filter(|m| m[0] == "d").cloned().collect();
        let large_canvas_cnt = canvas_item.iter().map(is_empty_canvas).fold(0.0, f64::max);
        canvas_item.retain(|m| is_empty_canvas(m) >= 0.55 * large_canvas_cnt);
        let canvas_total = canvas_item.iter().filter(|m| m[3].is_empty()).count();
        let non_canvas_media: Vec<Vec<&str>> = canvas_item
            .into_iter()
            .filter(|m| !m[3].is_empty())
            .collect();
        signals.large_canvas_count = signals.large_canvas_count.max(canvas_total);
        signals.js_blob_img_count = signals.js_blob_img_count.max(non_canvas_media.len());

        if canvas_total > 0
            && matches!(canvas_policy, crate::engine_tune::CanvasReadPolicy::AskUser)
        {
            let html_img_count = all_rows
                .iter()
                .filter(|m| m[0] == "u" && !m[3].is_empty() && !is_junk_url(m[3], false))
                .count()
                + non_canvas_media.len();
            let mut labels = signals.to_labels();
            labels.push(format!("canvas_count:{canvas_total}"));
            labels.push(format!("html_images:{html_img_count}"));
            result = Err(UrlMangaError::CanvasProtected {
                url: url.to_owned(),
                signals: labels,
            });
            break;
        }

        if !non_canvas_media.is_empty() && canvas_total == 0 {
            let mut raw_media_list = Vec::new();
            let mut media_order: Vec<String> = Vec::new();
            let mut media_data: std::collections::HashMap<String, String> =
                std::collections::HashMap::new();
            let mut protected_err = false;
            for m in non_canvas_media {
                if cancel.is_cancelled() {
                    result = Err(UrlMangaError::Cancelled);
                    break;
                }
                let is_media_url = m[3].starts_with("blob:") || m[3].starts_with("data:image/");
                if is_media_url {
                    media_order.push(m[3].to_owned());
                    if media_data.contains_key(m[3]) {
                        continue;
                    }
                }
                match extract_media_row(tab.as_ref(), m[1], m[3], cancel).await {
                    Ok(Some(data_url)) => {
                        if is_media_url {
                            media_data.insert(m[3].to_owned(), data_url);
                        } else {
                            raw_media_list.push(data_url);
                        }
                    }
                    Ok(None) => {}
                    Err(UrlMangaError::ProtectedContent(_)) => {
                        protected_err = true;
                        signals.protected_error = true;
                        break;
                    }
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                }
            }
            if cancel.is_cancelled() {
                result = Err(UrlMangaError::Cancelled);
                break;
            }
            let mut media_list =
                assemble_collected_media(&media_order, &media_data, &raw_media_list);
            if !protected_err && !media_list.is_empty() {
                if media_list.len() < 120 {
                    match scroll_and_collect_html_media(
                        tab.as_ref(),
                        raw_media_list.clone(),
                        &mut media_order,
                        &mut media_data,
                        cancel,
                    )
                    .await
                    {
                        Ok(scrolled) => media_list = scrolled,
                        Err(UrlMangaError::ProtectedContent(_)) => {
                            signals.protected_error = true;
                            media_list = Vec::new();
                        }
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
                if !media_list.is_empty() && media_list.len() <= 4 {
                    match step_paged_html_media(
                        tab.as_ref(),
                        raw_media_list,
                        &mut media_order,
                        &mut media_data,
                        cancel,
                    )
                    .await
                    {
                        Ok(stepped) => media_list = stepped,
                        Err(UrlMangaError::ProtectedContent(_)) => {
                            signals.protected_error = true;
                            media_list = Vec::new();
                        }
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
                if !media_list.is_empty() {
                    match download_and_save_stats(
                        c,
                        &media_list,
                        &final_url,
                        dir,
                        cancel,
                        on_img,
                        1,
                    )
                    .await
                    {
                        Ok((n, _)) if n > 0 => {
                            let dom = tab.html(cancel).await.unwrap_or_default();
                            result = Ok(Some((n, media_list, dom, 0)));
                            break;
                        }
                        Ok((_, dec_fail)) => {
                            signals.decode_failed_count += dec_fail;
                        }
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
            }
        }

        let mut img_item: Vec<Vec<&str>> =
            all_rows.iter().filter(|m| m[0] == "u").cloned().collect();
        let large_img_cnt = img_item.iter().map(is_empty_canvas).fold(0.0, f64::max);
        img_item.retain(|m| is_empty_canvas(m) >= 0.55 * large_img_cnt);
        let mut url_list = Vec::new();
        let mut rtx_map: Vec<(String, String)> = Vec::new();
        for m in img_item {
            rtx_map.push((m[3].to_string(), m[1].to_string()));
            url_list.push(m[3].to_string());
        }

        let mut matched = false;
        let mut paged_stepped = false;
        if url_list.len() <= 5
            && let Ok(global_raw) = tab.eval_str(COLLECT_GLOBAL_IMG_ARRAYS, cancel).await
        {
            let global_urls: Vec<String> = global_raw
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !is_junk_url(l, false))
                .map(str::to_owned)
                .collect();
            if global_urls.len() >= MIN_PAGE_COUNT && global_urls.len() > url_list.len() {
                url_list = global_urls;
            }
        }
        if url_list.len() <= 5 {
            let has_paged = tab
                .eval_str(HAS_PAGED_IMG_TRIGGER, cancel)
                .await
                .ok()
                .is_some_and(|v| v.trim() == "1");
            if has_paged && !tried_scroll_switch {
                tried_scroll_switch = true;
                if tab
                    .eval_str(TRY_SWITCH_SCROLL_MODE, cancel)
                    .await
                    .ok()
                    .is_some_and(|v| v.trim() == "CLICKED")
                {
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => {
                            result = Err(UrlMangaError::Cancelled);
                            break;
                        }
                        () = tokio::time::sleep(Duration::from_millis(1600)) => {}
                    }
                    let _ = tab.eval_async(WAIT_SPA, cancel).await;
                    let _ = tab.eval_async(SCROLL_SCRIPT, cancel).await;
                    if let Ok(s2) = tab.eval_str(COLLECT_IMGS_SCRIPT, cancel).await {
                        let mut m2: Vec<Vec<&str>> = s2
                            .lines()
                            .map(|l| l.splitn(4, '\t').collect::<Vec<_>>())
                            .filter(|m| m.len() == 4 && m[0] == "u")
                            .collect();
                        let max_count_alt = m2.iter().map(is_empty_canvas).fold(0.0, f64::max);
                        m2.retain(|m| is_empty_canvas(m) >= 0.55 * max_count_alt);
                        if m2.len() > url_list.len() {
                            url_list.clear();
                            rtx_map.clear();
                            for m in m2 {
                                rtx_map.push((m[3].to_string(), m[1].to_string()));
                                url_list.push(m[3].to_string());
                            }
                        }
                    }
                }
            }
            if !url_list.is_empty() && url_list.len() <= 5 && has_paged {
                match step_paged_images(tab.as_ref(), url_list.clone(), &final_url, cancel).await {
                    Ok(stepped)
                        if stepped.len() >= 2
                            && (stepped.len() > url_list.len() || url_list.len() <= 3) =>
                    {
                        url_list = stepped;
                        paged_stepped = true;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        result = Err(e);
                        break;
                    }
                }
            }
        }
        let min_needed = if domain_rule.is_some()
            || matches!(
                canvas_policy,
                crate::engine_tune::CanvasReadPolicy::HtmlCssOnly
            ) {
            1
        } else if paged_stepped {
            2
        } else {
            MIN_PAGE_COUNT
        };
        let groups = select_image_groups(url_list.clone(), current_chap_num, true);
        let mut candidates: Vec<Vec<String>> = if groups.is_empty() && url_list.len() >= min_needed
        {
            vec![url_list.clone()]
        } else {
            groups
        };
        let best_dom_len = candidates.iter().map(Vec::len).max().unwrap_or(0);
        if let Ok(parsed_u) = Url::parse(&final_url)
            && let Ok(cap_raw) = tab.eval_str(COLLECT_CAPTURED_JSON, cancel).await
            && !cap_raw.is_empty()
        {
            let net_imgs = extract_images_from_captured_json(&cap_raw, &parsed_u);
            let net_groups = select_image_groups(net_imgs, current_chap_num, false);
            let best_net_len = net_groups.iter().map(Vec::len).max().unwrap_or(0);
            if best_net_len > best_dom_len && best_net_len >= MIN_PAGE_COUNT {
                let mut merged = net_groups;
                merged.extend(candidates);
                candidates = merged;
            }
        }
        let mut tuned_candidates: Vec<(Vec<String>, Vec<String>)> =
            candidates.into_iter().map(|g| (g, Vec::new())).collect();
        if let Some(rule) = domain_rule {
            let dom_for_rule = tab.html(cancel).await.unwrap_or_default();
            let live_for_rule = tab
                .eval_str("location.href", cancel)
                .await
                .ok()
                .filter(|u_s| u_s.starts_with("http://") || u_s.starts_with("https://"))
                .map_or_else(|| final_url.clone(), |u_s| strip_url_fragment(&u_s));
            if let Ok(parsed_live) = Url::parse(&live_for_rule) {
                let mut origin_urls = tuned_candidates
                    .first()
                    .map_or_else(|| url_list.clone(), |(g, _)| g.clone());
                if let Some(ref filter) = rule.active_filter {
                    let mut base_snap = crate::engine_tune::extract_baseline_manga_snapshot(
                        &dom_for_rule,
                        &parsed_live,
                        crate::engine_tune::StoppedEngine::MangaWebViewDom,
                    );
                    if !origin_urls.is_empty() {
                        base_snap.images.clone_from(&origin_urls);
                    }
                    let filtered = crate::engine_tune::apply_manga_filter_rule(
                        &dom_for_rule,
                        &parsed_live,
                        crate::engine_tune::StoppedEngine::MangaWebViewDom,
                        filter,
                        &base_snap,
                    );
                    if !filtered.images.is_empty() {
                        origin_urls = filtered.images;
                    }
                }
                if rule.active_level != 0 {
                    let pool = crate::engine_tune::build_manga_level_pool(
                        &dom_for_rule,
                        &parsed_live,
                        crate::engine_tune::StoppedEngine::MangaWebViewDom,
                        &origin_urls,
                    );
                    let (base_part, exp_part) =
                        crate::engine_tune::split_manga_level_urls(&pool, rule.active_level);
                    if !base_part.is_empty() {
                        tuned_candidates.insert(0, (base_part, exp_part));
                    }
                } else if rule.active_filter.is_some() && !origin_urls.is_empty() {
                    tuned_candidates.insert(0, (origin_urls, Vec::new()));
                }
            }
        }
        for (g, exp) in tuned_candidates {
            let dom_now = tab.html(cancel).await.unwrap_or_default();
            let live_url = tab
                .eval_str("location.href", cancel)
                .await
                .ok()
                .filter(|u_s| u_s.starts_with("http://") || u_s.starts_with("https://"))
                .map_or_else(|| final_url.clone(), |u_s| strip_url_fragment(&u_s));
            let has_subpage = Url::parse(&live_url)
                .ok()
                .and_then(|pu| find_next_subpage_url(&dom_now, &pu))
                .is_some();
            if has_subpage {
                tab.close().await;
                let combined = collect_subpage_images_webview(
                    &live_url,
                    &dom_now,
                    g,
                    web,
                    user_agent,
                    current_chap_num,
                    cancel,
                )
                .await?;
                match download_and_save_with_expansion(
                    c, &combined, &exp, &live_url, dir, cancel, on_img, min_needed,
                )
                .await
                {
                    Ok((n, _, failed_exp)) if n > 0 => {
                        return Ok(Some((n, combined, dom_now, failed_exp)));
                    }
                    Err(UrlMangaError::Cancelled) => return Err(UrlMangaError::Cancelled),
                    Ok(_) | Err(_) => {
                        if let Ok(fb_tab) = web.open(&live_url, user_agent, cancel).await {
                            let b64_imgs = capture_webview_images(
                                fb_tab.as_ref(),
                                &combined,
                                &[],
                                cancel,
                                &mut cors_guard,
                            )
                            .await;
                            let b64_exp = if exp.is_empty() {
                                Vec::new()
                            } else {
                                capture_webview_images(
                                    fb_tab.as_ref(),
                                    &exp,
                                    &[],
                                    cancel,
                                    &mut cors_guard,
                                )
                                .await
                            };
                            fb_tab.close().await;
                            let cap_failed = exp.len().saturating_sub(b64_exp.len());
                            if b64_imgs.len() >= min_needed
                                && let Ok((n, _, save_failed)) = download_and_save_with_expansion(
                                    c, &b64_imgs, &b64_exp, &live_url, dir, cancel, on_img,
                                    min_needed,
                                )
                                .await
                                && n > 0
                            {
                                return Ok(Some((
                                    n,
                                    b64_imgs,
                                    dom_now,
                                    cap_failed.saturating_add(save_failed),
                                )));
                            }
                        }
                        return Ok(None);
                    }
                }
            }
            match download_and_save_with_expansion(
                c, &g, &exp, &live_url, dir, cancel, on_img, min_needed,
            )
            .await
            {
                Ok((n, _, failed_exp)) if n > 0 => {
                    result = Ok(Some((n, g, dom_now, failed_exp)));
                    matched = true;
                    break;
                }
                Ok((_, dec_fail, _)) => {
                    signals.decode_failed_count += dec_fail;
                    let b64_imgs =
                        capture_webview_images(tab.as_ref(), &g, &rtx_map, cancel, &mut cors_guard)
                            .await;
                    let b64_exp = if exp.is_empty() {
                        Vec::new()
                    } else {
                        capture_webview_images(
                            tab.as_ref(),
                            &exp,
                            &rtx_map,
                            cancel,
                            &mut cors_guard,
                        )
                        .await
                    };
                    let cap_failed = exp.len().saturating_sub(b64_exp.len());
                    if b64_imgs.len() >= min_needed
                        && let Ok((n, _, save_failed)) = download_and_save_with_expansion(
                            c, &b64_imgs, &b64_exp, &live_url, dir, cancel, on_img, min_needed,
                        )
                        .await
                        && n > 0
                    {
                        result = Ok(Some((
                            n,
                            b64_imgs,
                            dom_now,
                            cap_failed.saturating_add(save_failed),
                        )));
                        matched = true;
                        break;
                    }
                }
                Err(UrlMangaError::Cancelled) => {
                    result = Err(UrlMangaError::Cancelled);
                    matched = true;
                    break;
                }
                Err(_) => {
                    let b64_imgs =
                        capture_webview_images(tab.as_ref(), &g, &rtx_map, cancel, &mut cors_guard)
                            .await;
                    let b64_exp = if exp.is_empty() {
                        Vec::new()
                    } else {
                        capture_webview_images(
                            tab.as_ref(),
                            &exp,
                            &rtx_map,
                            cancel,
                            &mut cors_guard,
                        )
                        .await
                    };
                    let cap_failed = exp.len().saturating_sub(b64_exp.len());
                    if b64_imgs.len() >= min_needed
                        && let Ok((n, _, save_failed)) = download_and_save_with_expansion(
                            c, &b64_imgs, &b64_exp, &live_url, dir, cancel, on_img, min_needed,
                        )
                        .await
                        && n > 0
                    {
                        result = Ok(Some((
                            n,
                            b64_imgs,
                            dom_now,
                            cap_failed.saturating_add(save_failed),
                        )));
                        matched = true;
                        break;
                    }
                }
            }
        }
        if matched {
            break;
        }
    }

    if matches!(result, Ok(None))
        && let Ok(parsed_u) = Url::parse(url)
        && let Ok(cap_raw) = tab.eval_str(COLLECT_CAPTURED_JSON, cancel).await
    {
        let net_imgs = extract_images_from_captured_json(&cap_raw, &parsed_u);
        for g in select_image_groups(net_imgs, current_chap_num, false) {
            match download_and_save_stats(c, &g, url, dir, cancel, on_img, MIN_PAGE_COUNT).await {
                Ok((n, _)) if n > 0 => {
                    let dom = tab.html(cancel).await.unwrap_or_default();
                    result = Ok(Some((n, g, dom, 0)));
                    break;
                }
                Ok((_, dec_fail)) => {
                    signals.decode_failed_count += dec_fail;
                }
                Err(UrlMangaError::Cancelled) => {
                    result = Err(UrlMangaError::Cancelled);
                    break;
                }
                Err(_) => {}
            }
        }
    }

    if matches!(result, Ok(None)) {
        if let Ok(sig_raw) = tab.eval_str(DETECT_CANVAS_SIGNALS, cancel).await
            && let Some((canvas_summary, bl_s)) = sig_raw.trim().split_once('\t')
        {
            signals.large_canvas_count = signals
                .large_canvas_count
                .max(canvas_summary.parse::<usize>().unwrap_or(0));
            signals.js_blob_img_count = signals
                .js_blob_img_count
                .max(bl_s.parse::<usize>().unwrap_or(0));
        }
        let dom = tab.html(cancel).await.unwrap_or_default();
        let live_url_str = tab
            .eval_str("location.href", cancel)
            .await
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
            .unwrap_or_else(|| final_url.clone());
        let post_challenge = failure::detect_challenge_markers(None, None, &dom, false);
        if !post_challenge.is_empty() {
            result = Err(UrlMangaError::Challenge {
                url: live_url_str,
                status: None,
                markers: post_challenge,
            });
        } else if let Ok(post_u) = Url::parse(&live_url_str).or_else(|_| Url::parse(url)) {
            let init_u = Url::parse(url).unwrap_or_else(|_| post_u.clone());
            if let Some(gate) = check_access_block_without_content(&init_u, &post_u, &dom) {
                result = Err(gate);
            } else if signals.is_protected() {
                let mut labels = signals.to_labels();
                if signals.large_canvas_count > 0 {
                    labels.push(format!("canvas_count:{}", signals.large_canvas_count));
                }
                labels.push("html_images:0".to_owned());
                result = Err(UrlMangaError::CanvasProtected {
                    url: url.to_owned(),
                    signals: labels,
                });
            }
        } else if signals.is_protected() {
            let mut labels = signals.to_labels();
            if signals.large_canvas_count > 0 {
                labels.push(format!("canvas_count:{}", signals.large_canvas_count));
            }
            labels.push("html_images:0".to_owned());
            result = Err(UrlMangaError::CanvasProtected {
                url: url.to_owned(),
                signals: labels,
            });
        }
    }
    tab.close().await;
    result
}

#[derive(Debug, Clone, Default)]
pub struct WebPreview {
    pub dom: String,
    pub final_url: Option<String>,
    pub preview_pages: Vec<String>,
    pub is_chapter_doc: bool,
    pub canvas_count: usize,
    pub captured_json: String,
    pub challenge_markers: Vec<String>,
}

pub async fn fetch_web_preview(
    url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
) -> Result<Option<WebPreview>, UrlMangaError> {
    fetch_web_preview_with_ua(url, web, cancel, UA, false).await
}

async fn capture_web_preview_snapshot(
    tab: &dyn WebViewTab,
    fallback_url: &str,
    out: &mut WebPreview,
    cancel: &CancellationToken,
) {
    out.dom = tab.html(cancel).await.unwrap_or_default();
    out.captured_json = tab
        .eval_str(COLLECT_CAPTURED_JSON, cancel)
        .await
        .unwrap_or_default();
    out.final_url = tab
        .eval_str("location.href", cancel)
        .await
        .ok()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"));
    let eff_url = out.final_url.as_deref().unwrap_or(fallback_url);
    let has_content = !out.preview_pages.is_empty()
        || out.canvas_count > 0
        || Url::parse(eff_url)
            .ok()
            .is_some_and(|u| has_rendered_manga_content(&out.dom, &u));
    out.challenge_markers = failure::detect_challenge_markers(None, None, &out.dom, has_content);
}

async fn expand_series_dom_and_scroll(tab: &dyn WebViewTab, cancel: &CancellationToken) {
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        if !cancel.is_cancelled() {
            let _ = tab.eval_async(EXPAND_CHAPTERS_DOM, cancel).await;
        }
        if !cancel.is_cancelled() {
            let _ = tab.eval_async(SERIES_SCROLL_SCRIPT, cancel).await;
        }
    })
    .await;
}

pub(crate) fn pick_richer_series_dom(
    initial_dom: String,
    final_dom: String,
    base_url: &str,
) -> String {
    if initial_dom.is_empty() {
        return final_dom;
    }
    if final_dom.is_empty() {
        return initial_dom;
    }
    let Ok(parsed) = Url::parse(base_url) else {
        return final_dom;
    };
    let init_ch = meta::extract_chapter_list(&Html::parse_document(&initial_dom), &parsed).len();
    let final_ch = meta::extract_chapter_list(&Html::parse_document(&final_dom), &parsed).len();
    if init_ch > final_ch {
        return initial_dom;
    }
    if init_ch == final_ch
        && init_ch > 0
        && meta::detect_dom_chapter_pagination(&initial_dom).is_some()
        && meta::detect_dom_chapter_pagination(&final_dom).is_none()
    {
        return initial_dom;
    }
    final_dom
}

fn series_dom_needs_expansion(dom: &str, base_url: &str) -> bool {
    let ch_count = Url::parse(base_url).ok().map_or(0, |u| {
        meta::extract_chapter_list(&Html::parse_document(dom), &u).len()
    });
    let already_paginated = meta::detect_dom_chapter_pagination(dom).is_some();
    if already_paginated && ch_count >= 5 {
        return false;
    }
    ch_count < 15 || meta::html_has_chapter_load_more(dom)
}

fn map_webview_open_error(msg: String) -> Result<Option<Box<dyn WebViewTab>>, UrlMangaError> {
    if msg.contains("WEBVIEW_UNAVAILABLE")
        || msg.contains("net_error")
        || failure::is_reset_error_text(&msg)
        || failure::is_timeout_error_text(&msg)
        || failure::is_offline_error_text(&msg)
    {
        Err(UrlMangaError::Network(msg))
    } else {
        Ok(None)
    }
}

pub async fn fetch_series_chapters_webview_fast(
    url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    user_agent: &str,
) -> Result<Option<WebPreview>, UrlMangaError> {
    if !web.available() {
        return Ok(None);
    }
    let Some(tab) = (match web.open_lightweight(url, user_agent, cancel).await {
        Ok(t) => Some(t),
        Err(msg) => map_webview_open_error(msg)?,
    }) else {
        return Ok(None);
    };
    let raw_snapshot = tab
        .eval_str(UPDATE_WEBVIEW_SNAPSHOT_JS, cancel)
        .await
        .unwrap_or_default();
    let cancelled = cancel.is_cancelled();
    if cancelled {
        tab.close().await;
        return Err(UrlMangaError::Cancelled);
    }
    let (dom, raw_href, captured_json) = if let Ok(parsed) =
        serde_json::from_str::<serde_json::Value>(&raw_snapshot)
        && parsed.is_object()
    {
        (
            parsed
                .get("dom")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            parsed
                .get("href")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            parsed
                .get("cap")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        )
    } else {
        let fallback_dom = tab.html(cancel).await.unwrap_or_default();
        let fallback_href = tab
            .eval_str("location.href", cancel)
            .await
            .unwrap_or_default();
        let fallback_cap = tab
            .eval_str(COLLECT_CAPTURED_JSON, cancel)
            .await
            .unwrap_or_default();
        (fallback_dom, fallback_href, fallback_cap)
    };
    tab.close().await;
    if cancel.is_cancelled() {
        return Err(UrlMangaError::Cancelled);
    }
    if let Some(net_err) = detect_webview_net_error(&raw_href, &dom) {
        return Err(UrlMangaError::Network(net_err));
    }
    let live_url = if raw_href.starts_with("http://") || raw_href.starts_with("https://") {
        strip_url_fragment(&raw_href)
    } else {
        url.to_owned()
    };
    let has_content = Url::parse(&live_url)
        .ok()
        .is_some_and(|u| has_rendered_manga_content(&dom, &u));
    let challenge_markers = failure::detect_challenge_markers(None, None, &dom, has_content);
    if !challenge_markers.is_empty() {
        return Err(UrlMangaError::Challenge {
            url: live_url,
            status: None,
            markers: challenge_markers,
        });
    }
    Ok(Some(WebPreview {
        dom,
        captured_json,
        final_url: Some(live_url),
        ..WebPreview::default()
    }))
}

pub async fn fetch_series_web_preview(
    url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    user_agent: &str,
) -> Result<Option<WebPreview>, UrlMangaError> {
    if !web.available() {
        return Ok(None);
    }
    let Some(tab) = (match web.open_lightweight(url, user_agent, cancel).await {
        Ok(t) => Some(t),
        Err(msg) => map_webview_open_error(msg)?,
    }) else {
        return Ok(None);
    };
    let (initial_dom, live_url) =
        match probe_webview_initial_dom_with_wait(tab.as_ref(), url, WAIT_SERIES_SPA, cancel).await
        {
            Ok(pair) => pair,
            Err(e) => {
                tab.close().await;
                return Err(e);
            }
        };
    let mut out = WebPreview::default();
    if series_dom_needs_expansion(&initial_dom, &live_url) {
        expand_series_dom_and_scroll(tab.as_ref(), cancel).await;
    }
    let cancelled = cancel.is_cancelled();
    if !cancelled {
        capture_web_preview_snapshot(tab.as_ref(), &live_url, &mut out, cancel).await;
        out.dom = pick_richer_series_dom(initial_dom, out.dom, &live_url);
    }
    tab.close().await;
    if cancelled {
        return Err(UrlMangaError::Cancelled);
    }
    if !out.challenge_markers.is_empty() {
        return Err(UrlMangaError::Challenge {
            url: out.final_url.unwrap_or_else(|| url.to_owned()),
            status: None,
            markers: out.challenge_markers,
        });
    }
    Ok(Some(out))
}

async fn finalize_web_preview_snapshot(
    tab: &dyn WebViewTab,
    initial_dom: String,
    live_url: &str,
    expand_chapters: bool,
    out: &mut WebPreview,
    cancel: &CancellationToken,
) -> bool {
    if expand_chapters && !out.is_chapter_doc {
        let pre_expand_dom = tab.html(cancel).await.unwrap_or_default();
        let best_before = pick_richer_series_dom(initial_dom, pre_expand_dom, live_url);
        if series_dom_needs_expansion(&best_before, live_url) {
            expand_series_dom_and_scroll(tab, cancel).await;
        }
        if cancel.is_cancelled() {
            return true;
        }
        capture_web_preview_snapshot(tab, live_url, out, cancel).await;
        out.dom = pick_richer_series_dom(best_before, std::mem::take(&mut out.dom), live_url);
        false
    } else {
        capture_web_preview_snapshot(tab, live_url, out, cancel).await;
        if !out.is_chapter_doc {
            out.dom = pick_richer_series_dom(initial_dom, std::mem::take(&mut out.dom), live_url);
        }
        cancel.is_cancelled()
    }
}

pub async fn fetch_web_preview_with_ua(
    url: &str,
    web: &dyn WebViewBridge,
    cancel: &CancellationToken,
    user_agent: &str,
    expand_chapters: bool,
) -> Result<Option<WebPreview>, UrlMangaError> {
    if !web.available() {
        return Ok(None);
    }
    let Some(tab) = (match web.open(url, user_agent, cancel).await {
        Ok(t) => Some(t),
        Err(msg) => map_webview_open_error(msg)?,
    }) else {
        return Ok(None);
    };
    let (initial_dom, live_url) = match probe_webview_initial_dom(tab.as_ref(), url, cancel).await {
        Ok(pair) => pair,
        Err(e) => {
            tab.close().await;
            return Err(e);
        }
    };
    let current_chap_num = chapter_number_from_doc(&Html::parse_document(&initial_dom));
    let mut out = WebPreview::default();
    let mut cancelled = false;
    let preview_started = std::time::Instant::now();
    for attempt in 0..2 {
        if cancel.is_cancelled() {
            cancelled = true;
            break;
        }
        if attempt > 0 && preview_started.elapsed() >= Duration::from_secs(6) {
            break;
        }
        let _ = tab.eval_async(SCROLL_SCRIPT, cancel).await;
        if cancel.is_cancelled() {
            cancelled = true;
            break;
        }
        let Ok(s) = tab.eval_str(COLLECT_IMGS_SCRIPT, cancel).await else {
            if cancel.is_cancelled() {
                cancelled = true;
                break;
            }
            continue;
        };
        let entry_item: Vec<Vec<&str>> = s
            .lines()
            .map(|l| l.splitn(4, '\t').collect::<Vec<_>>())
            .filter(|m| m.len() == 4)
            .collect();
        let canvases = entry_item.iter().filter(|m| m[0] == "d").count();
        out.canvas_count = out.canvas_count.max(canvases);
        let url_list: Vec<String> = entry_item
            .iter()
            .filter(|m| m[0] == "u")
            .map(|m| m[3].to_string())
            .collect();
        if let Some(first) = select_image_groups(url_list.clone(), current_chap_num, true)
            .into_iter()
            .next()
        {
            out.preview_pages = first;
            out.is_chapter_doc = true;
        } else if canvases >= 1 {
            out.is_chapter_doc = true;
        } else if !url_list.is_empty()
            && tab
                .eval_str(HAS_PAGED_IMG_TRIGGER, cancel)
                .await
                .ok()
                .is_some_and(|v| v.trim() == "1")
        {
            out.preview_pages = url_list;
            out.is_chapter_doc = true;
        }
        if out.is_chapter_doc || !entry_item.is_empty() {
            break;
        }
    }
    if !cancelled {
        cancelled = finalize_web_preview_snapshot(
            tab.as_ref(),
            initial_dom,
            &live_url,
            expand_chapters,
            &mut out,
            cancel,
        )
        .await;
    }
    tab.close().await;
    if cancelled {
        return Err(UrlMangaError::Cancelled);
    }
    if !out.challenge_markers.is_empty() && !out.is_chapter_doc {
        return Err(UrlMangaError::Challenge {
            url: out.final_url.unwrap_or_else(|| url.to_owned()),
            status: None,
            markers: out.challenge_markers,
        });
    }
    Ok(Some(out))
}

pub fn series_dir_name(u: &Url) -> String {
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

pub fn read_layer_cache(root: &Path, h: &str) -> Option<usize> {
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

pub fn write_layer_cache(root: &Path, h: &str, k: usize) {
    let path = root.join(".lop");
    let prev_val = fs::read_to_string(&path).unwrap_or_default();
    let mut m: Vec<String> = prev_val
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

pub fn append_error_log(root: &Path, u: &str, detail: &str) {
    let _ = fs::create_dir_all(root);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("loi.log"))
    {
        let _ = writeln!(f, "{u}\t{detail}");
    }
}
