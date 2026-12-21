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

pub mod download;
pub mod failure;
pub mod meta;
pub mod rating_sources;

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
use meta::{chapter_number_from_doc, extract_chapter_number_str};

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
pub const MIN_PAGE_COUNT: usize = 3;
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
pub const SCROLL_SCRIPT: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const u0=location.href;const t0=Date.now();const bad=/(?:^|[-_\s])(banner|promo|recommend|related|sidebar|widget|modal|popup|dialog|qrcode|qr-code|qr-dialog|view-dialog|down-qr|weixin|wechat|erweima|ewm|download|app-down|vip|vip-box|vip-tip|float-box|fixed-bar|avatar|comment|social|share|advert|ads?|guess|carousel|swiper|more-comic|other-manga|card-list|comic-card|hot-list|footer|header|navbar)(?:$|[-_\s])/i;const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|grey|transparent|1x1)\.(?:gif|png|jpg|svg)/i;const isBad=e=>{for(let p=e;p&&p.nodeType===1;p=p.parentElement){if(/^(HEADER|NAV|FOOTER|ASIDE)$/.test(p.tagName))return true;const ci=(p.className&&typeof p.className==='string'?p.className:'')+' '+(p.id||'');if(bad.test(ci))return true;try{if(getComputedStyle(p).position==='fixed')return true}catch(_){}if(p.tagName==='A'){const h=(p.getAttribute('href')||'').trim();if(h&&h!=='#'&&!/^javascript:/i.test(h)&&!/\.(jpe?g|png|webp|avif|gif|bmp)(\?|$)/i.test(h))return true}}return false};if(!Array.isArray(window.__rtmagaScrollImgs))window.__rtmagaScrollImgs=[];const seen=new Set(window.__rtmagaScrollImgs.map(x=>x[1]));const snap=()=>{for(const e of document.querySelectorAll('img')){if(isBad(e))continue;const r=e.getBoundingClientRect();let u=e.currentSrc||e.src||'';if(!u||ph.test(u)||/^data:image\/gif/i.test(u)){const ds=e.getAttribute('data-src')||e.getAttribute('data-original')||e.getAttribute('data-lazy-src')||'';if(ds&&!ph.test(ds))u=ds;else continue}if(!/^https?:/i.test(u))continue;const nw=e.naturalWidth||0,nh=e.naturalHeight||0;if(e.complete&&nw>0&&(nw<240||nh<240))continue;if(e.complete&&nw>0&&nw===nh&&nw<=600)continue;if(e.complete&&nh>0&&((nh<=540&&nw>nh*1.42)||nw>nh*1.65))continue;const rw=Math.max(nw,Math.round(r.width||0),Number(e.getAttribute('data-w')||0));const rh=Math.max(nh,Math.round(r.height||0),Number(e.getAttribute('data-h')||0));if(rw<240||rh<240)continue;if(!seen.has(u)){seen.add(u);window.__rtmagaScrollImgs.push([Math.round(r.width||rw),u.slice(0,2048)])}}};const waitVis=async()=>{for(let j=0;j<3;j++){const pend=[...document.querySelectorAll('img')].some(e=>{if(isBad(e)||e.complete)return false;const u=e.currentSrc||e.src||'';if(!/^https?:/i.test(u)||ph.test(u))return false;const r=e.getBoundingClientRect();return r.bottom>0&&r.top<innerHeight&&r.width>=200&&r.height>=200});if(!pend)break;await w(120)}};let k=[],h=[],d=0,y='';const docH=()=>Math.max(document.documentElement.scrollHeight||0,document.body?document.body.scrollHeight:0);const xong=()=>scrollY+innerHeight>=docH()-4&&k.every(e=>e.scrollTop+e.clientHeight>=e.scrollHeight-4);snap();for(let i=0;i<120&&d<2&&location.href===u0&&Date.now()-t0<9500;i++){if(i%8===0){const all=[...document.querySelectorAll('*')];k=all.filter(e=>e.scrollHeight>e.clientHeight+80&&(/auto|scroll|overlay/.test(getComputedStyle(e).overflowY)||(e.clientHeight>=innerHeight*0.4&&e.querySelectorAll('img,canvas').length>=2)));h=all.filter(e=>e.scrollWidth>e.clientWidth+200&&/auto|scroll|overlay/.test(getComputedStyle(e).overflowX))}scrollBy(0,Math.max(420,Math.round(innerHeight*0.75)));window.dispatchEvent(new Event('scroll'));k.forEach(e=>{const st=Math.max(420,Math.round(e.clientHeight*0.75));e.scrollTop=Math.min(e.scrollHeight,e.scrollTop+st);e.dispatchEvent(new Event('scroll'))});h.forEach(e=>{e.scrollBy(-e.clientWidth*0.8,0);e.scrollBy(e.clientWidth*0.8,0)});await w(180);await waitVis();snap();const s=docH()+':'+k.map(e=>e.scrollHeight+','+Math.round(e.scrollTop)).join()+':'+h.map(e=>e.scrollLeft).join();d=xong()&&s===y?d+1:0;y=s}for(let j=0;j<4;j++){const pend=[...document.querySelectorAll('img')].some(e=>{if(isBad(e)||e.complete)return false;const u=e.currentSrc||e.src||'';if(!/^https?:/i.test(u)||ph.test(u))return false;const r=e.getBoundingClientRect();return Math.max(r.width||0,Number(e.getAttribute('data-w')||0))>=240&&Math.max(r.height||0,Number(e.getAttribute('data-h')||0))>=240});if(!pend)break;await w(150)}snap();return 'ok'})()"#;
pub const WAIT_SPA: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));for(let i=0;i<16;i++){const cs=[...document.querySelectorAll('canvas')].filter(c=>{const r=c.getBoundingClientRect();return Math.max(c.width||0,r.width||0)>=240&&Math.max(c.height||0,r.height||0)>=240});if(cs.length>=1){await w(450);return 'canvas'}const im=[...document.querySelectorAll('img')].filter(e=>{const r=e.getBoundingClientRect();return Math.max(e.naturalWidth||0,r.width||0)>=240&&Math.max(e.naturalHeight||0,r.height||0)>=240});if(im.length>=3){await w(300);return 'img'}await w(250)}return 'timeout'})()"#;
pub const COLLECT_IMGS_SCRIPT: &str = r#"(()=>{const bad=/(?:^|[-_\s])(banner|promo|recommend|related|sidebar|widget|modal|popup|dialog|qrcode|qr-code|qr-dialog|view-dialog|down-qr|weixin|wechat|erweima|ewm|download|app-down|vip|vip-box|vip-tip|float-box|fixed-bar|avatar|comment|social|share|advert|ads?|guess|carousel|swiper|more-comic|other-manga|card-list|comic-card|hot-list|footer|header|navbar)(?:$|[-_\s])/i;const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|grey|transparent|1x1)\.(?:gif|png|jpg|svg)/i;const isBadImg=e=>{for(let p=e;p&&p.nodeType===1;p=p.parentElement){if(/^(HEADER|NAV|FOOTER|ASIDE)$/.test(p.tagName))return true;const ci=(p.className&&typeof p.className==='string'?p.className:'')+' '+(p.id||'');if(bad.test(ci))return true;try{if(getComputedStyle(p).position==='fixed')return true}catch(_){}if(p.tagName==='A'){const h=(p.getAttribute('href')||'').trim();if(h&&h!=='#'&&!/^javascript:/i.test(h)&&!/\.(jpe?g|png|webp|avif|gif|bmp)(\?|$)/i.test(h))return true}}return false};const o=[];const seenU=new Set();let n=0;for(const e of document.querySelectorAll('img,canvas')){const c=e.tagName==='CANVAS';if(!c&&isBadImg(e))continue;const r=e.getBoundingClientRect();const nw=c?0:(e.naturalWidth||0),nh=c?0:(e.naturalHeight||0);if(!c&&e.complete&&nw>0&&(nw<240||nh<240))continue;if(!c&&e.complete&&nw>0&&nw===nh&&nw<=600)continue;if(!c&&e.complete&&nh>0&&((nh<=540&&nw>nh*1.42)||nw>nh*1.65))continue;const w=c?Math.max(e.width||0,Math.round(r.width||0)):Math.max(nw,Math.round(r.width||0),Number(e.getAttribute('data-w')||0));const h=c?Math.max(e.height||0,Math.round(r.height||0)):Math.max(nh,Math.round(r.height||0),Number(e.getAttribute('data-h')||0));if(w<240||h<240)continue;let u=c?'':(e.currentSrc||e.src||'');if(!c&&(!u||ph.test(u)||/^data:image\/gif/i.test(u))){const ds=e.getAttribute('data-src')||e.getAttribute('data-original')||e.getAttribute('data-lazy-src')||'';if(ds&&!ph.test(ds))u=ds;else continue}if(!c&&!u)continue;e.dataset.rtx=n;const su=c?'':u.slice(0,2048);if(su)seenU.add(su);o.push((c||/^(blob|data):/.test(su)?'d':'u')+'\t'+n+'\t'+Math.round(r.width||w)+'\t'+su);n++}if(Array.isArray(window.__rtmagaScrollImgs)){for(const pair of window.__rtmagaScrollImgs){const w=pair[0]||0,su=pair[1]||'';if(su&&!seenU.has(su)){seenU.add(su);o.push('u\t-1\t'+w+'\t'+su)}}}return o.join('\n')})()"#;
pub const COLLECT_GLOBAL_IMG_ARRAYS: &str = r#"(()=>{const imgRx=/^https?:\/\/[^"'\s<>]+\.(?:jpe?g|png|webp|avif|gif)(?:![A-Za-z0-9._-]{1,24}|-[A-Za-z0-9._-]{2,24}|\.h)?(?:\?[^"'\s<>]*)?$/i;const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|logo|icon|avatar|banner|thumb)/i;let best=[];for(const k of Object.keys(window)){if(k.startsWith('__rtmaga'))continue;let v;try{v=window[k]}catch(_){continue}if(!Array.isArray(v)||v.length<3||v.length>300)continue;const urls=[];for(const item of v){if(typeof item==='string'){const s=item.trim();if(imgRx.test(s)&&!ph.test(s))urls.push(s)}}if(urls.length>=3&&urls.length*5>=v.length*4&&urls.length>best.length)best=urls}return best.join('\n')})()"#;
pub const TRY_SWITCH_SCROLL_MODE: &str = r#"(()=>{const rx=/^(?:卷轴|卷軸|条漫|條漫|下拉阅读|下拉閱讀|连续阅读|連續閱讀|长图|長圖|long\s*strip|webtoon|all\s*pages|scroll\s*mode)$/i;let target=null;for(const el of document.querySelectorAll('#readModeMenu,[id*="readmode" i],[class*="readmode" i],[id*="read-mode" i],[class*="read-mode" i],a,button,li,[role="button"]')){const txt=(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();const ttl=(el.getAttribute('title')||el.getAttribute('aria-label')||'').trim();if(txt.length>24)continue;if(rx.test(txt)||rx.test(ttl)){target=el;break}}if(!target)return 'NONE';setTimeout(()=>{try{target.click()}catch(_){}},0);return 'CLICKED'})()"#;
pub const HAS_PAGED_IMG_TRIGGER: &str = r#"(()=>{const chNext=/下一[章话話回节節]|next\s*chapter|阅览下一章节|閱覽下一章節|下章/i;const pgNext=/^(?:下一[页頁]|next\s*page|次へ|次のページ|다음\s*페이지|trang\s*(?:sau|tiếp))$/i;const jsNext=/shownext|nextpage|next_page|gonext|nextimg/i;if(document.querySelector('#pageNext,#nextPage,.nextpage,.next-page,.page-next'))return '1';for(const el of document.querySelectorAll('a,button,[role="button"]')){const h=(el.getAttribute('href')||'').trim();const txt=(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();const ttl=(el.getAttribute('title')||el.getAttribute('aria-label')||'').trim();const all=txt+' '+ttl;if(chNext.test(all))continue;if(/^javascript:/i.test(h)&&jsNext.test(h))return '1';const r=el.getBoundingClientRect();if((r.width>0&&r.height>0)&&(pgNext.test(txt)||pgNext.test(ttl)))return '1'}return '0'})()"#;
pub const READ_MAIN_IMG_STATE: &str = r#"(()=>{const ph=/(?:pixel|blank|spacer|loading\d*|loader\d*|placeholder|default_img|grey|transparent|1x1)\.(?:gif|png|jpg|svg)/i;const bad=/(?:^|[-_\s])(banner|promo|recommend|related|sidebar|widget|modal|popup|dialog|qrcode|qr-code|qr-dialog|view-dialog|down-qr|weixin|wechat|erweima|ewm|download|app-down|vip|vip-box|vip-tip|float-box|fixed-bar|avatar|comment|social|share|advert|ads?|guess|carousel|swiper|footer|header|navbar)(?:$|[-_\s])/i;const isBad=e=>{for(let p=e;p&&p.nodeType===1;p=p.parentElement){if(/^(HEADER|NAV|FOOTER|ASIDE)$/.test(p.tagName))return true;const ci=(p.className&&typeof p.className==='string'?p.className:'')+' '+(p.id||'');if(bad.test(ci))return true;try{if(getComputedStyle(p).position==='fixed')return true}catch(_){}}return false};let best='',area=0;for(const e of document.querySelectorAll('img')){if(isBad(e))continue;const u=e.currentSrc||e.src||'';if(!/^https?:/i.test(u)||ph.test(u))continue;const nw=e.naturalWidth||0,nh=e.naturalHeight||0;if(!e.complete||nw<240||nh<240)continue;if(nw===nh&&nw<=600)continue;if((nh<=540&&nw>nh*1.42)||nw>nh*1.65)continue;const a=nw*nh;if(a>area){area=a;best=u}}return location.pathname+'\t'+best})()"#;
pub const CLICK_PAGED_IMG_NEXT: &str = r#"(()=>{const chNext=/下一[章话話回节節]|next\s*chapter|阅览下一章节|閱覽下一章節|下章/i;const pgNext=/^(?:下一[页頁]|next\s*page|次へ|次のページ|다음\s*페이지|trang\s*(?:sau|tiếp))$/i;const jsNext=/shownext|nextpage|next_page|gonext|nextimg/i;let target=document.querySelector('#pageNext,#nextPage,.nextpage,.next-page,.page-next');if(!target){for(const el of document.querySelectorAll('a,button,[role="button"]')){const h=(el.getAttribute('href')||'').trim();const txt=(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();const ttl=(el.getAttribute('title')||el.getAttribute('aria-label')||'').trim();const all=txt+' '+ttl;if(chNext.test(all))continue;if(/^javascript:/i.test(h)&&jsNext.test(h)){target=el;break}const r=el.getBoundingClientRect();if((r.width>0&&r.height>0)&&(pgNext.test(txt)||pgNext.test(ttl))){target=el;break}}}if(!target)return 'NONE';setTimeout(()=>{try{target.click()}catch(_){}},0);return 'CLICKED'})()"#;
pub const EXTRACT_MEDIA_SCRIPT: &str = r#"(()=>{try{const e=document.querySelector('[data-rtx="@N"]');if(!e)return '';const isBlank=cv=>{try{const ctx=cv.getContext('2d');if(!ctx||cv.width<10||cv.height<10)return false;const pts=[[0.1,0.1],[0.5,0.2],[0.9,0.1],[0.2,0.5],[0.5,0.5],[0.8,0.5],[0.1,0.9],[0.5,0.8],[0.9,0.9]];let first=null;for(const [fx,fy] of pts){const d=ctx.getImageData(Math.floor(cv.width*fx),Math.floor(cv.height*fy),1,1).data;const k=d[0]+','+d[1]+','+d[2]+','+d[3];if(first===null)first=k;else if(k!==first)return false}return true}catch(_){return false}};if(e.tagName==='CANVAS'){if(isBlank(e))return '';let d='';try{d=e.toDataURL('image/webp',0.9)}catch(_){}if(!d||!d.startsWith('data:image/'))d=e.toDataURL('image/png');return d}const c=document.createElement('canvas');c.width=e.naturalWidth;c.height=e.naturalHeight;c.getContext('2d').drawImage(e,0,0);let d='';try{d=c.toDataURL('image/webp',0.9)}catch(_){}if(!d||!d.startsWith('data:image/'))d=c.toDataURL('image/png');return d}catch(err){return 'ERR:'+(err&&err.name?err.name:'')+':'+String(err)}})()"#;
pub const SCROLL_STEP: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const k=[...document.querySelectorAll('*')].filter(e=>e.scrollHeight>e.clientHeight+150&&/auto|scroll/.test(getComputedStyle(e).overflowY));const before=scrollY+':'+k.map(e=>e.scrollTop).join();scrollBy(0,Math.max(300,Math.round(innerHeight*0.85)));k.forEach(e=>e.scrollBy(0,Math.max(300,Math.round(e.clientHeight*0.85))));await w(350);const after=scrollY+':'+k.map(e=>e.scrollTop).join();return before===after?'end':'moved'})()"#;
pub const STEP_PAGE_RTL: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const ev=k=>({key:k,code:k,keyCode:k==='ArrowLeft'?37:39,which:k==='ArrowLeft'?37:39,bubbles:true,cancelable:true});window.dispatchEvent(new KeyboardEvent('keydown',ev('ArrowLeft')));document.dispatchEvent(new KeyboardEvent('keydown',ev('ArrowLeft')));const c=document.querySelector('canvas');if(c){const r=c.getBoundingClientRect();const x=Math.max(8,Math.round(r.left+r.width*0.12));const y=Math.round(r.top+r.height*0.5);const t=document.elementFromPoint(x,y)||c;t.dispatchEvent(new MouseEvent('click',{bubbles:true,cancelable:true,clientX:x,clientY:y}))}await w(500);return 'ok'})()"#;
pub const STEP_PAGE_LTR: &str = r#"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const ev=k=>({key:k,code:k,keyCode:k==='ArrowLeft'?37:39,which:k==='ArrowLeft'?37:39,bubbles:true,cancelable:true});window.dispatchEvent(new KeyboardEvent('keydown',ev('ArrowRight')));document.dispatchEvent(new KeyboardEvent('keydown',ev('ArrowRight')));const c=document.querySelector('canvas');if(c){const r=c.getBoundingClientRect();const x=Math.min(innerWidth-8,Math.round(r.left+r.width*0.88));const y=Math.round(r.top+r.height*0.5);const t=document.elementFromPoint(x,y)||c;t.dispatchEvent(new MouseEvent('click',{bubbles:true,cancelable:true,clientX:x,clientY:y}))}await w(500);return 'ok'})()"#;
pub const FETCH_IMG_B64: &str = r#"(async()=>{try{const r=await fetch(@U,{credentials:'include'});if(!r.ok)return '';const b=await r.blob();return await new Promise(res=>{const f=new FileReader();f.onloadend=()=>res(typeof f.result==='string'?f.result:'');f.onerror=()=>res('');f.readAsDataURL(b)})}catch(_){return ''}})()"#;
pub const COLLECT_CAPTURED_JSON: &str = r#"(()=>{try{const a=Array.isArray(window.__rtmagaCapJson)?window.__rtmagaCapJson:[];return JSON.stringify(a)}catch(_){return '[]'}})()"#;
pub const DETECT_CANVAS_SIGNALS: &str = r#"(()=>{let cv=0,bl=0;for(const c of document.querySelectorAll('canvas')){const r=c.getBoundingClientRect();if(Math.max(c.width||0,r.width||0)>=200&&Math.max(c.height||0,r.height||0)>=200)cv++}for(const i of document.querySelectorAll('img')){const u=i.currentSrc||i.src||'';if(/^(blob|data:image\/)/i.test(u)){const r=i.getBoundingClientRect();if(Math.max(i.naturalWidth||0,r.width||0)>=200&&Math.max(i.naturalHeight||0,r.height||0)>=200)bl++}}return cv+'\t'+bl})()"#;
pub const EXPAND_CHAPTERS_DOM: &str = r##"(async()=>{const w=t=>new Promise(r=>setTimeout(r,t));const rx=/^(?:chapters?|episodes?|all\s+chapters?|show\s+all|load\s+more|view\s+all|see\s+all|more\s+chapters?|danh\s+sách\s+chương|xem\s+thêm|tất\s+cả|話一覧|もっと見る|すべて見る|목록|더보기|전체보기|ตอนทั้งหมด)$/i;let clicked=0;for(const el of document.querySelectorAll('button,[role="tab"],[role="button"],a[href="#"],a[href^="javascript"]')){if(clicked>=3)break;const t=(el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();if(!t||t.length>40||!rx.test(t))continue;const r=el.getBoundingClientRect();if(r.width<=0||r.height<=0)continue;try{el.click();clicked++;await w(450)}catch(_){}}return String(clicked)})()"##;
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

pub fn build_http_client() -> Result<Client, UrlMangaError> {
    Client::builder()
        .user_agent(UA)
        .cookie_store(false)
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(60))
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
        if is_image_file && is_non_content_img_ancestor(e) {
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

pub fn extract_layer_raw(t: &str, base_url_obj: &Url) -> Vec<String> {
    let re = Regex::new(
        r#"(?i)["'(]([^"'()\s<>]+?\.(?:jpe?g|png|webp|avif|gif)(?:![A-Za-z0-9._-]{1,24}|-[A-Za-z0-9._-]{2,24}|\.h)?(?:\?[^"'()\s<>]*)?)["')]"#,
    )
    .unwrap();
    re.captures_iter(&clean_whitespace(t))
        .filter_map(|c| resolve_relative_url(base_url_obj, &c[1]))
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
    let mut out = Vec::new();
    for u in url_list {
        if cancel.is_cancelled() {
            break;
        }
        if let Ok(Ok(t)) = tokio::time::timeout(
            Duration::from_secs(4),
            fetch_html(c, u.as_str(), base_url_obj.as_str(), cancel),
        )
        .await
        {
            out.extend(extract_layer_html(&t, &u));
            out.extend(extract_layer_raw(&t, &u));
        }
    }
    out
}

pub fn is_junk_url(u: &str, cover_data: bool) -> bool {
    u.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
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

#[expect(
    clippy::too_many_lines,
    reason = "access gate checks for login, paywall, and protected canvas"
)]
pub fn check_access_block(html: &str, final_url: &Url) -> Option<UrlMangaError> {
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
    if is_protected_canvas_html(html) {
        return Some(UrlMangaError::ProtectedContent(final_url.to_string()));
    }
    if !select_image_groups(extract_layer_html(html, final_url), None, false).is_empty()
        || !select_image_groups(extract_layer_raw(html, final_url), None, false).is_empty()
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
    let has_visible_pwd = Selector::parse(r#"input[type="password" i]"#)
        .ok()
        .is_some_and(|s| {
            let is_hidden_or_chrome = |el: &scraper::ElementRef<'_>| {
                let v = el.value();
                v.attr("hidden").is_some()
                    || v.attr("aria-hidden")
                        .is_some_and(|x| x.eq_ignore_ascii_case("true"))
                    || v.attr("style").is_some_and(|st| {
                        let st = st.to_ascii_lowercase().replace(' ', "");
                        st.contains("display:none") || st.contains("visibility:hidden")
                    })
                    || matches!(v.name(), "header" | "nav" | "footer" | "aside")
                    || ["class", "id"].iter().any(|k| {
                        v.attr(k).is_some_and(|c| {
                            let c = c.to_ascii_lowercase();
                            [
                                "modal", "popup", "dialog", "dropdown", "drawer", "sidebar",
                                "header", "footer", "nav", "menu", "hidden", "d-none", "hide",
                            ]
                            .iter()
                            .any(|w| c.contains(w))
                        })
                    })
            };
            doc.select(&s).any(|el| {
                !is_hidden_or_chrome(&el)
                    && !el
                        .ancestors()
                        .filter_map(scraper::ElementRef::wrap)
                        .any(|a| is_hidden_or_chrome(&a))
            })
        });
    if has_visible_pwd
        && meta::extract_chapter_list(&doc, final_url).is_empty()
        && meta::chapter_from_option(&doc, final_url).is_empty()
    {
        return Some(UrlMangaError::LoginRequired(final_url.to_string()));
    }
    let wall_text = Selector::parse(
        r#"title, h1, h2, [class*="paywall" i], [id*="paywall" i], [class*="locked" i], [class*="login" i], [id*="login" i], [class*="auth" i], [class*="require" i]"#,
    )
    .ok()
    .map(|s| {
        doc.select(&s)
            .filter(|el| {
                !el.ancestors()
                    .filter_map(scraper::ElementRef::wrap)
                    .any(|a| matches!(a.value().name(), "header" | "nav" | "footer" | "aside"))
            })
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
        "login required",
        "please log in",
        "please sign in",
        "must be logged in",
        "account required",
        "đăng nhập để đọc",
        "vui lòng đăng nhập",
        "yêu cầu đăng nhập",
        "cần đăng nhập",
        "đăng nhập bằng",
        "登录后阅读",
        "请先登录",
        "请登录",
        "ログインが必要",
        "ログインして",
        "로그인이 필요",
        "회원 전용",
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
        "paid chapter",
        "locked chapter",
        "unlock with coins",
        "coins to unlock",
        "buy coins",
        "vip only",
        "trả phí",
        "mua chương",
        "付费章节",
        "开通vip",
        "有料会員",
        "購入する",
        "유료",
    ]
    .iter()
    .any(|k| wall_text.contains(k))
    {
        return Some(UrlMangaError::PaidContent(final_url.to_string()));
    }
    None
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
    let r = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(UrlMangaError::Cancelled),
        res = c.get(u).header(REFERER, rf).send() => res.map_err(|e| UrlMangaError::Network(format_error_chain(&e)))?,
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
    let has_images = !select_image_groups(extract_layer_html(&html, &final_url), None, false)
        .is_empty()
        || !select_image_groups(extract_layer_raw(&html, &final_url), None, false).is_empty();
    let challenge_markers = failure::detect_challenge_markers(
        Some(status.as_u16()),
        cf_mitigated.as_deref(),
        &html,
        has_images,
    );
    if !challenge_markers.is_empty() {
        return Err(UrlMangaError::Challenge {
            url: final_url.to_string(),
            status: Some(status.as_u16()),
            markers: challenge_markers,
        });
    }
    if !status.is_success() {
        if let Some(gate) = check_access_block(&html, &final_url) {
            return Err(gate);
        }
        return Err(UrlMangaError::Network(format!(
            "HTTP {} for {}",
            status.as_u16(),
            final_url
        )));
    }
    if let Some(gate) = check_access_block(&html, &final_url) {
        return Err(gate);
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
    let rf = [Some(clean_tc), origin, None];
    let mut last_http: Option<u16> = None;
    let mut last_transport: Option<String> = None;
    for (i, r) in rf.iter().enumerate() {
        if cancel.is_cancelled() {
            return ByteFetch::Cancelled;
        }
        let mut q = c
            .get(u)
            .header(ACCEPT, "image/avif,image/webp,image/apng,image/*,*/*;q=0.8");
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
                    Ok(b) => return ByteFetch::Ok(b.to_vec()),
                    Err(e) => last_transport = Some(e.to_string()),
                }
            }
            Ok(r) => {
                last_http = Some(r.status().as_u16());
            }
            Err(e) => {
                last_transport = Some(e.to_string());
            }
        }
        let delay = Duration::from_millis(300 * (u64::try_from(i).unwrap_or(0) + 1));
        tokio::select! {
            biased;
            () = cancel.cancelled() => return ByteFetch::Cancelled,
            () = tokio::time::sleep(delay) => {}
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
    let sem = Arc::new(Semaphore::new(4));
    let mut handles = Vec::with_capacity(url_list.len());
    for u in url_list {
        let sem_ref = Arc::clone(&sem);
        let c_ref = c.clone();
        let u_owned = u.clone();
        let tc_owned = tc.to_owned();
        let cancel_ref = cancel.clone();
        handles.push(tokio::spawn(async move {
            let Ok(_permit) = sem_ref.acquire().await else {
                return None;
            };
            fetch_bytes(&c_ref, &u_owned, &tc_owned, &cancel_ref).await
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
    let sem = Arc::new(Semaphore::new(4));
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
                res = fetch_bytes_outcome(&c_ref, &u_owned, &tc_owned, &cancel_ref) => res,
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

async fn capture_webview_images(
    tab: &dyn WebViewTab,
    urls: &[String],
    rtx_map: &[(String, String)],
    cancel: &CancellationToken,
) -> Vec<String> {
    let mut out = Vec::new();
    for u in urls {
        if cancel.is_cancelled() {
            break;
        }
        let mut got = None;
        if let Some((_, idx)) = rtx_map.iter().find(|(url_item, _)| url_item == u)
            && let Ok(data_url) = tab
                .eval_str(&EXTRACT_MEDIA_SCRIPT.replace("@N", idx), cancel)
                .await
            && data_url.starts_with("data:image/")
        {
            got = Some(data_url);
        }
        if got.is_none()
            && let Ok(quoted) = serde_json::to_string(u)
            && let Ok(data_url) = tab
                .eval_str(&FETCH_IMG_B64.replace("@U", &quoted), cancel)
                .await
            && data_url.starts_with("data:image/")
        {
            got = Some(data_url);
        }
        if let Some(d) = got {
            out.push(d);
        }
    }
    out
}

async fn scroll_and_collect_canvases(
    tab: &dyn WebViewTab,
    initial: Vec<String>,
    cancel: &CancellationToken,
) -> Result<Vec<String>, UrlMangaError> {
    let mut collected = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let sig = |s: &str| -> String {
        let len = s.len();
        let head = &s[..len.min(96)];
        let mid_start = len / 2;
        let mid = &s[mid_start..len.min(mid_start + 96)];
        let tail = &s[len.saturating_sub(96)..];
        format!("{len}:{head}:{mid}:{tail}")
    };
    for d in initial {
        if seen.insert(sig(&d)) {
            collected.push(d);
        }
    }
    let _ = tab.eval_str("window.scrollTo(0,0);'ok'", cancel).await;
    let mut no_move_or_new = 0_usize;
    for _ in 0..80 {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
        }
        let Ok(s) = tab.eval_str(COLLECT_IMGS_SCRIPT, cancel).await else {
            break;
        };
        let mut added = false;
        for l in s.lines() {
            let m: Vec<&str> = l.splitn(4, '\t').collect();
            if m.len() == 4
                && m[0] == "d"
                && let Ok(d) = tab
                    .eval_str(&EXTRACT_MEDIA_SCRIPT.replace("@N", m[1]), cancel)
                    .await
            {
                if d.starts_with("ERR:") && d.to_ascii_lowercase().contains("protected canvas") {
                    return Err(UrlMangaError::ProtectedContent(String::new()));
                }
                if d.starts_with("data:image/") && seen.insert(sig(&d)) {
                    collected.push(d);
                    added = true;
                }
            }
        }
        let moved = tab.eval_str(SCROLL_STEP, cancel).await.unwrap_or_default();
        if added {
            no_move_or_new = 0;
        } else if moved == "end" {
            no_move_or_new += 2;
        } else {
            no_move_or_new += 1;
        }
        if no_move_or_new >= 4 || collected.len() >= 120 {
            break;
        }
    }
    Ok(collected)
}

async fn step_paged_canvases(
    tab: &dyn WebViewTab,
    initial: Vec<String>,
    cancel: &CancellationToken,
) -> Result<Vec<String>, UrlMangaError> {
    let mut collected = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let sig = |s: &str| -> String {
        let len = s.len();
        let head = &s[..len.min(96)];
        let mid_start = len / 2;
        let mid = &s[mid_start..len.min(mid_start + 96)];
        let tail = &s[len.saturating_sub(96)..];
        format!("{len}:{head}:{mid}:{tail}")
    };
    for d in initial {
        if seen.insert(sig(&d)) {
            collected.push(d);
        }
    }
    for script in [STEP_PAGE_RTL, STEP_PAGE_LTR] {
        let mut stale = 0_usize;
        let mut gained_any = false;
        while collected.len() < 120 && stale < 3 {
            if cancel.is_cancelled() {
                return Err(UrlMangaError::Cancelled);
            }
            let _ = tab.eval_async(script, cancel).await;
            let Ok(s) = tab.eval_str(COLLECT_IMGS_SCRIPT, cancel).await else {
                break;
            };
            let mut added = false;
            for l in s.lines() {
                let m: Vec<&str> = l.splitn(4, '\t').collect();
                if m.len() == 4
                    && m[0] == "d"
                    && let Ok(d) = tab
                        .eval_str(&EXTRACT_MEDIA_SCRIPT.replace("@N", m[1]), cancel)
                        .await
                {
                    if d.starts_with("ERR:") && d.to_ascii_lowercase().contains("protected canvas")
                    {
                        return Err(UrlMangaError::ProtectedContent(String::new()));
                    }
                    if d.starts_with("data:image/") && seen.insert(sig(&d)) {
                        collected.push(d);
                        added = true;
                        gained_any = true;
                    }
                }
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
    Ok(collected)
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
    while collected.len() < 120 && stale < 3 && started.elapsed() < Duration::from_secs(55) {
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
        for poll_i in 0..32 {
            let wait_ms = if poll_i < 10 { 60 } else { 110 };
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
    for _ in 0..15 {
        if cancel.is_cancelled() {
            return Err(UrlMangaError::Cancelled);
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
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "handles SPA wait, 3 alternating canvas/img rounds, network capture, challenge detection, and canvas protection gating"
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
    if !web.available() {
        return Ok(None);
    }
    let Ok(tab) = web.open(url, user_agent, cancel).await else {
        return Ok(None);
    };
    let _ = tab.eval_async(WAIT_SPA, cancel).await;
    let initial_dom = tab.html(cancel).await.unwrap_or_default();
    let final_url = tab
        .eval_str("location.href", cancel)
        .await
        .ok()
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map_or_else(|| url.to_owned(), |s| strip_url_fragment(&s));
    let initial_challenge = failure::detect_challenge_markers(None, None, &initial_dom, false);
    if !initial_challenge.is_empty() {
        tab.close().await;
        return Err(UrlMangaError::Challenge {
            url: final_url,
            status: None,
            markers: initial_challenge,
        });
    }
    if let Ok(parsed_u) = Url::parse(&final_url)
        && let Some(gate) = check_access_block(&initial_dom, &parsed_u)
    {
        tab.close().await;
        return Err(gate);
    }
    let mut result = Ok(None);
    let mut signals = failure::CanvasSignals::default();
    let current_chap_num = match current_chap_num {
        Some(h) => Some(h),
        None => chapter_number_from_doc(&Html::parse_document(&initial_dom)),
    };
    let mut tried_scroll_switch = false;
    for round in 0..3 {
        if cancel.is_cancelled() {
            result = Err(UrlMangaError::Cancelled);
            break;
        }
        let skip_scroll = if round == 0 {
            let has_paged = tab
                .eval_str(HAS_PAGED_IMG_TRIGGER, cancel)
                .await
                .ok()
                .is_some_and(|v| v.trim() == "1");
            if has_paged {
                let has_cv = tab
                    .eval_str(DETECT_CANVAS_SIGNALS, cancel)
                    .await
                    .ok()
                    .and_then(|s| {
                        s.trim()
                            .split_once('\t')
                            .map(|(c, _)| c.parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0)
                    > 0;
                !has_cv
            } else {
                false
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
        if !canvas_item.is_empty() {
            let canvas_total = canvas_item.iter().filter(|m| m[3].is_empty()).count();
            let blob_cnt = canvas_item.iter().filter(|m| !m[3].is_empty()).count();
            signals.large_canvas_count = signals.large_canvas_count.max(canvas_total);
            signals.js_blob_img_count = signals.js_blob_img_count.max(blob_cnt);
            let mut canvas_list = Vec::new();
            let mut protected_err = false;
            for m in canvas_item {
                if cancel.is_cancelled() {
                    result = Err(UrlMangaError::Cancelled);
                    break;
                }
                if let Ok(data_url) = tab
                    .eval_str(&EXTRACT_MEDIA_SCRIPT.replace("@N", m[1]), cancel)
                    .await
                {
                    if data_url.starts_with("ERR:") {
                        let low_err = data_url.to_ascii_lowercase();
                        if low_err.contains("protected canvas")
                            || low_err.contains("securityerror")
                            || low_err.contains("tainted")
                        {
                            protected_err = true;
                            signals.protected_error = true;
                            break;
                        }
                    }
                    if data_url.starts_with("data:image/") {
                        canvas_list.push(data_url);
                    }
                }
            }
            if cancel.is_cancelled() {
                result = Err(UrlMangaError::Cancelled);
                break;
            }
            if !protected_err && !canvas_list.is_empty() {
                if canvas_list.len() <= 4 {
                    match scroll_and_collect_canvases(tab.as_ref(), canvas_list, cancel).await {
                        Ok(scrolled) => canvas_list = scrolled,
                        Err(UrlMangaError::ProtectedContent(_)) => {
                            signals.protected_error = true;
                            canvas_list = Vec::new();
                        }
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
                if !canvas_list.is_empty() && canvas_list.len() < MIN_PAGE_COUNT {
                    match step_paged_canvases(tab.as_ref(), canvas_list, cancel).await {
                        Ok(stepped) => canvas_list = stepped,
                        Err(UrlMangaError::ProtectedContent(_)) => {
                            signals.protected_error = true;
                            canvas_list = Vec::new();
                        }
                        Err(e) => {
                            result = Err(e);
                            break;
                        }
                    }
                }
                if !canvas_list.is_empty() {
                    match download_and_save_stats(
                        c,
                        &canvas_list,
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
                            result = Ok(Some((n, canvas_list, dom)));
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
        let min_needed = if paged_stepped { 2 } else { MIN_PAGE_COUNT };
        let groups = select_image_groups(url_list.clone(), current_chap_num, true);
        let candidates: Vec<Vec<String>> = if groups.is_empty() && url_list.len() >= min_needed {
            vec![url_list]
        } else {
            groups
        };
        for g in candidates {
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
                match download_and_save_stats(
                    c, &combined, &live_url, dir, cancel, on_img, min_needed,
                )
                .await
                {
                    Ok((n, _)) if n > 0 => {
                        return Ok(Some((n, combined, dom_now)));
                    }
                    Err(UrlMangaError::Cancelled) => return Err(UrlMangaError::Cancelled),
                    Ok(_) | Err(_) => {
                        if let Ok(fb_tab) = web.open(&live_url, user_agent, cancel).await {
                            let b64_imgs =
                                capture_webview_images(fb_tab.as_ref(), &combined, &[], cancel)
                                    .await;
                            fb_tab.close().await;
                            if b64_imgs.len() >= min_needed
                                && let Ok((n, _)) = download_and_save_stats(
                                    c, &b64_imgs, &live_url, dir, cancel, on_img, min_needed,
                                )
                                .await
                                && n > 0
                            {
                                return Ok(Some((n, b64_imgs, dom_now)));
                            }
                        }
                        return Ok(None);
                    }
                }
            }
            match download_and_save_stats(c, &g, &live_url, dir, cancel, on_img, min_needed).await {
                Ok((n, _)) if n > 0 => {
                    result = Ok(Some((n, g, dom_now)));
                    matched = true;
                    break;
                }
                Ok((_, dec_fail)) => {
                    signals.decode_failed_count += dec_fail;
                    let b64_imgs = capture_webview_images(tab.as_ref(), &g, &rtx_map, cancel).await;
                    if b64_imgs.len() >= min_needed
                        && let Ok((n, _)) = download_and_save_stats(
                            c, &b64_imgs, &live_url, dir, cancel, on_img, min_needed,
                        )
                        .await
                        && n > 0
                    {
                        result = Ok(Some((n, b64_imgs, dom_now)));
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
                    let b64_imgs = capture_webview_images(tab.as_ref(), &g, &rtx_map, cancel).await;
                    if b64_imgs.len() >= min_needed
                        && let Ok((n, _)) = download_and_save_stats(
                            c, &b64_imgs, &live_url, dir, cancel, on_img, min_needed,
                        )
                        .await
                        && n > 0
                    {
                        result = Ok(Some((n, b64_imgs, dom_now)));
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
                    result = Ok(Some((n, g, dom)));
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
        let post_challenge = failure::detect_challenge_markers(None, None, &dom, false);
        if !post_challenge.is_empty() {
            result = Err(UrlMangaError::Challenge {
                url: url.to_owned(),
                status: None,
                markers: post_challenge,
            });
        } else if let Ok(parsed_u) = Url::parse(url)
            && let Some(gate) = check_access_block(&dom, &parsed_u)
        {
            result = Err(gate);
        } else if signals.is_protected() {
            result = Err(UrlMangaError::CanvasProtected {
                url: url.to_owned(),
                signals: signals.to_labels(),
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
    out: &mut WebPreview,
    cancel: &CancellationToken,
) {
    out.dom = tab.html(cancel).await.unwrap_or_default();
    out.captured_json = tab
        .eval_str(COLLECT_CAPTURED_JSON, cancel)
        .await
        .unwrap_or_default();
    out.challenge_markers =
        failure::detect_challenge_markers(None, None, &out.dom, !out.preview_pages.is_empty());
    out.final_url = tab
        .eval_str("location.href", cancel)
        .await
        .ok()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"));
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
    let Ok(tab) = web.open(url, user_agent, cancel).await else {
        return Ok(None);
    };
    let _ = tab.eval_async(WAIT_SPA, cancel).await;
    let initial_dom = tab.html(cancel).await.unwrap_or_default();
    let initial_challenge = failure::detect_challenge_markers(None, None, &initial_dom, false);
    if !initial_challenge.is_empty() {
        tab.close().await;
        return Err(UrlMangaError::Challenge {
            url: url.to_owned(),
            status: None,
            markers: initial_challenge,
        });
    }
    if expand_chapters {
        let _ = tab.eval_async(EXPAND_CHAPTERS_DOM, cancel).await;
    }
    let current_chap_num = chapter_number_from_doc(&Html::parse_document(&initial_dom));
    let mut out = WebPreview::default();
    let mut cancelled = false;
    for _ in 0..2 {
        if cancel.is_cancelled() {
            cancelled = true;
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
        if out.is_chapter_doc {
            break;
        }
    }
    if !cancelled {
        capture_web_preview_snapshot(tab.as_ref(), &mut out, cancel).await;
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
