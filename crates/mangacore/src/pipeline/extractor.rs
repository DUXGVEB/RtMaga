use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use regex::Regex;
use reqwest::Client;
use reqwest::header::{ACCEPT, COOKIE, REFERER, USER_AGENT};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use url::Url;

use crate::diagnostics::redact_url_for_diagnostics;
use crate::http::CancellationToken;
use crate::pipeline::constants::{
    CHAPTER_HTML_FETCH_TIMEOUT_SECS, CHAPTER_PIPELINE_HARD_TIMEOUT_SECS,
    IMAGE_DOWNLOAD_TIMEOUT_SECS, LAYER3_API_FETCH_TIMEOUT_SECS, MAX_CONCURRENT_IMAGE_DOWNLOADS,
    MAX_PAGES_PER_CHAPTER, MAX_RETRY_ROUNDS, MIN_VALID_IMAGE_BYTES, RETRY_BACKOFF_MS,
    ROTATING_USER_AGENTS,
};
use crate::pipeline::image_filter::{
    CandidateSourceKind, CoverCheckOutcome, VisualImageCandidate, evaluate_cover_only,
    extract_page_metadata_hints, filter_and_order_candidates, normalize_compare_url,
};
use crate::pipeline::rule_cache::{
    CanvasMethodHint, StructuralRuleEntry, StructuralRuleKey, StructuralRuleStore,
};

static IMG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("img").expect("valid img selector"));
static SOURCE_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("picture source").expect("valid source selector"));
static NOSCRIPT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("noscript").expect("valid noscript selector"));
static SCRIPT_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script").expect("valid script selector"));
static STYLE_BG_SEL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("[style]").expect("valid style selector"));
static API_ATTR_SEL: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "[data-api], [data-chapter-api], [data-pages-url], link[type='application/json']",
    )
    .expect("valid api attr selector")
});
static BG_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"background(?:-image)?\s*:\s*[^;]*url\(\s*['"]?([^'")\s]+)['"]?\s*\)"#)
        .expect("valid bg url regex")
});
static QUOTED_IMG_URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["']((?:https?:|//|/)[^"'\s<>]{4,400}\.(?:jpg|jpeg|png|webp|gif|avif|bmp)(?:\?[^"'\s<>]{0,200})?)["']"#)
        .expect("valid quoted image url regex")
});
static API_ENDPOINT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["']((?:https?://[^"'\s<>]+|/[a-zA-Z0-9_./-]+)(?:api|chapter|pages|images)[^"'\s<>]{0,160})["']"#)
        .expect("valid api endpoint regex")
});
static CANVAS_TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)<canvas\b").expect("valid canvas tag regex"));
static CANVAS_SCRIPT_HINT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:getContext|drawImage)\s*\(").expect("valid canvas script hint regex")
});

pub const LAYER4_COLLECT_IMAGES_JS: &str = r#"(async function(noGrowthChecks){
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const startedAt = Date.now();
  await sleep(300);
  for (let w = 0; w < 8 && Date.now() - startedAt < 2500; w++) {
    if (document.querySelectorAll('canvas').length > 0 || document.querySelectorAll('img').length >= 3) break;
    await sleep(150);
  }
  const waitImg = (im) => new Promise((resolve) => {
    if (!im) return resolve();
    if (im.complete && (im.naturalWidth || 0) > 0) {
      if (typeof im.decode === 'function') {
        im.decode().then(resolve).catch(resolve);
      } else {
        resolve();
      }
      return;
    }
    const done = () => {
      im.removeEventListener('load', done);
      im.removeEventListener('error', done);
      resolve();
    };
    im.addEventListener('load', done, { once: true });
    im.addEventListener('error', done, { once: true });
    setTimeout(done, 450);
  });
  const findScrollableContainer = () => {
    let best = null;
    let bestScore = 0;
    const vw = window.innerWidth || 1080;
    const vh = window.innerHeight || 900;
    for (const el of document.querySelectorAll('main, article, section, div')) {
      const st = getComputedStyle(el);
      const oy = st.overflowY || '';
      const ox = st.overflowX || '';
      const canY = (oy === 'auto' || oy === 'scroll') && el.scrollHeight > el.clientHeight + 200;
      const canX = ((ox === 'auto' || ox === 'scroll') || /\bx\b/.test(st.scrollSnapType || '') || el.getAttribute('dir') === 'rtl') && el.scrollWidth > el.clientWidth + 200;
      if (!canY && !canX) continue;
      const r = el.getBoundingClientRect();
      if (r.width < vw * 0.4 || r.height < vh * 0.35) continue;
      const isRtl = st.direction === 'rtl' || el.getAttribute('dir') === 'rtl';
      const score = (canY ? el.scrollHeight : el.scrollWidth) * r.width;
      if (score > bestScore) {
        bestScore = score;
        best = { el, canY, canX, isRtl };
      }
    }
    return best;
  };
  let lastH = 0;
  let stable = 0;
  const scrollTarget = findScrollableContainer();
  for (let step = 0; step < 30 && Date.now() - startedAt < 6500; step++) {
    const docH = Math.max(document.body ? document.body.scrollHeight : 0, document.documentElement ? document.documentElement.scrollHeight : 0);
    const stepPx = Math.max(480, Math.floor((window.innerHeight || 900) * 0.95));
    const curY = window.scrollY || window.pageYOffset || 0;
    const nextY = Math.min(curY + stepPx, docH);
    window.scrollTo(0, nextY);
    if (scrollTarget && scrollTarget.el) {
      if (scrollTarget.canY) {
        scrollTarget.el.scrollTop = Math.min(
          scrollTarget.el.scrollTop + Math.max(480, Math.floor(scrollTarget.el.clientHeight * 0.95)),
          scrollTarget.el.scrollHeight
        );
      } else if (scrollTarget.canX) {
        const dx = Math.max(400, Math.floor(scrollTarget.el.clientWidth * 0.9));
        scrollTarget.el.scrollLeft = scrollTarget.isRtl
          ? scrollTarget.el.scrollLeft - dx
          : Math.min(scrollTarget.el.scrollLeft + dx, scrollTarget.el.scrollWidth);
      }
    }
    await sleep(90);
    const visImgs = Array.from(document.querySelectorAll('img')).filter((im) => {
      const r = im.getBoundingClientRect();
      return r.bottom >= -200 && r.top <= (window.innerHeight || 900) + 200;
    });
    await Promise.all(visImgs.slice(0, 12).map(waitImg));
    const newH = Math.max(
      document.body ? document.body.scrollHeight : 0,
      document.documentElement ? document.documentElement.scrollHeight : 0,
      scrollTarget && scrollTarget.el ? (scrollTarget.canY ? scrollTarget.el.scrollHeight : scrollTarget.el.scrollWidth) : 0
    );
    const atWinEnd = nextY >= docH - (window.innerHeight || 900) - 20;
    const atInnerEnd = !scrollTarget || !scrollTarget.el || (
      scrollTarget.canY
        ? scrollTarget.el.scrollTop + scrollTarget.el.clientHeight >= scrollTarget.el.scrollHeight - 20
        : Math.abs(scrollTarget.el.scrollLeft) + scrollTarget.el.clientWidth >= scrollTarget.el.scrollWidth - 20
    );
    if (atWinEnd && atInnerEnd) {
      if (newH <= lastH) {
        stable++;
        if (stable >= (noGrowthChecks || 2)) break;
      } else {
        stable = 0;
      }
    }
    lastH = Math.max(lastH, newH);
  }
  const countBlobVisuals = () => {
    const u = new Set();
    for (const im of document.querySelectorAll('img')) {
      const s = im.currentSrc || im.src || '';
      if (s.startsWith('blob:')) u.add(s);
    }
    const bgRx = /url\(\s*["']?(blob:[^"')]+)["']?\s*\)/i;
    for (const el of document.querySelectorAll('div, section, figure, li')) {
      const m = (getComputedStyle(el).backgroundImage || '').match(bgRx);
      if (m && m[1]) u.add(m[1]);
    }
    return u.size;
  };
  let lastBlobCnt = countBlobVisuals();
  if (lastBlobCnt > 0) {
    let blobStable = 0;
    for (let bw = 0; bw < 10 && blobStable < 2 && Date.now() - startedAt < 9500; bw++) {
      await sleep(250);
      const curCnt = countBlobVisuals();
      if (curCnt > lastBlobCnt) {
        lastBlobCnt = curCnt;
        blobStable = 0;
      } else {
        blobStable++;
      }
    }
  }
  const pagedUrls = [];
  const collectCurrentImgSrcs = () => {
    const out = [];
    for (const im of document.querySelectorAll('img')) {
      const s = im.currentSrc || im.getAttribute('src') || im.getAttribute('data-src') || im.getAttribute('data-original') || im.getAttribute('data-echo') || '';
      if (!s || s.startsWith('data:image/svg')) continue;
      const r = im.getBoundingClientRect();
      const nw = im.naturalWidth || Math.round(r.width) || 0;
      const nh = im.naturalHeight || Math.round(r.height) || 0;
      if (nw >= 260 && nh >= 260) {
        try { out.push({ url: new URL(s.trim(), location.href).href, w: nw, h: nh }); } catch (_) {}
      }
    }
    return out;
  };
  if (document.querySelectorAll('canvas').length === 0 && collectCurrentImgSrcs().length < 3) {
    const seenPaged = new Set();
    for (const entry of collectCurrentImgSrcs()) {
      if (!seenPaged.has(entry.url)) { seenPaged.add(entry.url); pagedUrls.push(entry); }
    }
    let noNewTurns = 0;
    for (let turn = 0; turn < 8 && noNewTurns < 2 && Date.now() - startedAt < 10000; turn++) {
      const nextBtn = document.querySelector('[aria-label*="next" i], [title*="next" i], button.next, .next-page, [data-action="next"]');
      if (nextBtn && typeof nextBtn.click === 'function') {
        nextBtn.click();
      } else {
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', code: 'ArrowRight', bubbles: true }));
      }
      await sleep(180);
      const before = seenPaged.size;
      for (const entry of collectCurrentImgSrcs()) {
        if (!seenPaged.has(entry.url)) { seenPaged.add(entry.url); pagedUrls.push(entry); }
      }
      if (seenPaged.size === before) noNewTurns++; else noNewTurns = 0;
    }
  }
  const mainEl = document.querySelector('main, article, [role="main"], .reader, .chapter-content, .reading-content') || document.body;
  const imgExtRe = /\.(?:jpe?g|png|webp|gif|avif|bmp)(?:\?|#|$)/i;
  const commentRe = /(?:^|[-_\s])(cmt|disqus|giscus|utterances|reply|replies|sticker|emoticon|emote|reaction|meme|chat|shoutbox|binh-?luan)(?:$|[-_\s])|comment|nt_comments|fb-comments/i;
  const isNavPromoEl = (el) => {
    if (!el || !el.closest) return false;
    if (el.closest('header, footer, nav, aside')) return true;
    for (let p = el; p && p.nodeType === 1; p = p.parentElement) {
      const ci = (typeof p.className === 'string' ? p.className : '') + ' ' + (p.id || '');
      if (commentRe.test(ci)) return true;
    }
    const anc = el.closest('a[href]');
    if (anc) {
      const href = (anc.getAttribute('href') || '').trim();
      if (href && !href.startsWith('#') && !href.startsWith('javascript:') && !imgExtRe.test(href)) {
        return true;
      }
    }
    return false;
  };
  const items = [];
  const pushItem = (url, el, kind) => {
    if (!url || typeof url !== 'string') return;
    if (isNavPromoEl(el)) return;
    if (el && el.nodeType === 1) {
      const st = getComputedStyle(el);
      if (st.display === 'none' || st.visibility === 'hidden' || parseFloat(st.opacity || '1') <= 0.01) return;
    }
    let abs = url.trim();
    if (!abs || abs.startsWith('data:image/svg')) return;
    try { abs = new URL(abs, location.href).href; } catch (_) {}
    const r = el && el.getBoundingClientRect ? el.getBoundingClientRect() : { top: 0, left: 0, width: 0, height: 0 };
    const scrollY = window.scrollY || window.pageYOffset || 0;
    const scrollX = window.scrollX || window.pageXOffset || 0;
    items.push({
      url: abs,
      top: r.top + scrollY,
      left: r.left + scrollX,
      width: Math.round((el && el.naturalWidth) || r.width || 0),
      height: Math.round((el && el.naturalHeight) || r.height || 0),
      inMain: !!(mainEl && el && mainEl.contains(el)),
      alt: (el && el.alt) || '',
      className: (el && typeof el.className === 'string') ? el.className : '',
      elementId: (el && el.id) || '',
      kind
    });
  };
  for (const im of document.querySelectorAll('img')) {
    const src = im.currentSrc || im.getAttribute('src') || im.getAttribute('data-src') || im.getAttribute('data-original') || im.getAttribute('data-lazy-src') || im.getAttribute('data-echo') || im.getAttribute('data-image') || im.getAttribute('data-real-src') || im.getAttribute('data-actualsrc') || im.getAttribute('data-cdn') || '';
    if (src) pushItem(src, im, 'img');
    const ss = im.getAttribute('srcset') || im.getAttribute('data-srcset') || '';
    if (!src && ss) {
      const first = ss.split(',').pop().trim().split(/\s+/)[0];
      if (first) pushItem(first, im, 'srcset');
    }
  }
  const seenItemUrls = new Set(items.map((x) => x.url));
  for (let pi = 0; pi < pagedUrls.length; pi++) {
    const p = pagedUrls[pi];
    if (!seenItemUrls.has(p.url)) {
      seenItemUrls.add(p.url);
      items.push({ url: p.url, top: 100000 + pi * 100, left: 0, width: p.w, height: p.h, inMain: true, alt: '', className: '', elementId: '', kind: 'img' });
    }
  }
  if (typeof performance !== 'undefined' && typeof performance.getEntriesByType === 'function') {
    const cdnHintRe = /(?:\/(?:data|data-saver|pages?|images?|imgs?|manga|comic|chapter|uploads?|media|cdn)\/|\.(?:jpe?g|png|webp|gif|avif)(?:\?|#|$))/i;
    const resEntries = performance.getEntriesByType('resource') || [];
    let resOrder = 0;
    for (const re of resEntries) {
      const nm = (re && typeof re.name === 'string') ? re.name.trim() : '';
      if (!nm || seenItemUrls.has(nm) || !/^https?:\/\//i.test(nm)) continue;
      if (!cdnHintRe.test(nm)) continue;
      const init = (re.initiatorType || '').toLowerCase();
      const sz = re.encodedBodySize || re.transferSize || 0;
      if ((init === 'img' || init === 'fetch' || init === 'xmlhttprequest') && (sz === 0 || sz >= 18000)) {
        seenItemUrls.add(nm);
        items.push({ url: nm, top: 200000 + (resOrder++) * 100, left: 0, width: 0, height: 0, inMain: true, alt: '', className: '', elementId: '', kind: 'img' });
      }
    }
  }
  for (const srcEl of document.querySelectorAll('picture source[srcset], picture source[data-srcset]')) {
    const ss = srcEl.getAttribute('srcset') || srcEl.getAttribute('data-srcset') || '';
    const best = ss.split(',').pop().trim().split(/\s+/)[0];
    if (best) pushItem(best, srcEl.closest('picture') || srcEl, 'picture');
  }
  for (const el of document.querySelectorAll('div, section, figure, span, a')) {
    const bg = getComputedStyle(el).backgroundImage || '';
    const m = bg.match(/url\(["']?([^"')]+)["']?\)/i);
    if (m && m[1]) pushItem(m[1], el, 'background_image');
  }
  for (const ns of document.querySelectorAll('noscript')) {
    const raw = ns.textContent || '';
    const matches = raw.matchAll(/src=["']([^"']+)["']/gi);
    for (const m of matches) {
      if (m[1]) pushItem(m[1], ns.parentElement || ns, 'noscript');
    }
  }
  const rtlHoriz = !!(scrollTarget && scrollTarget.canX && scrollTarget.isRtl);
  items.sort((a, b) => (a.top - b.top) || (rtlHoriz ? (b.left - a.left) : (a.left - b.left)));
  const vw = window.innerWidth || 1080;
  const minCanvasW = vw * 0.3;
  const isStorySizedCanvas = (c, doc) => {
    const r = c.getBoundingClientRect();
    const st = (doc.defaultView || window).getComputedStyle(c);
    const vis = st.display !== 'none' && st.visibility !== 'hidden' && parseFloat(st.opacity || '1') > 0.01;
    const w = Math.round(Math.max(c.width || 0, r.width || 0));
    const h = Math.round(Math.max(c.height || 0, r.height || 0));
    const isFixed = st.position === 'fixed';
    if (!vis || w < minCanvasW || h < 200) return false;
    if (isFixed && (w < vw * 0.45 || h < 400)) return false;
    return true;
  };
  let canvasScope = mainEl;
  if (canvasScope && !Array.from(canvasScope.querySelectorAll('canvas')).some((c) => isStorySizedCanvas(c, document))) {
    canvasScope = document.body;
  }
  const canvases = [];
  let storyCanvasFound = 0;
  const collectCanvasesFromDoc = (doc, offsetTop, offsetLeft, scopeEl, fromSameOriginIframe) => {
    for (const c of doc.querySelectorAll('canvas')) {
      const r = c.getBoundingClientRect();
      const st = (doc.defaultView || window).getComputedStyle(c);
      const sy = (doc.defaultView || window).scrollY || 0;
      const sx = (doc.defaultView || window).scrollX || 0;
      const vis = st.display !== 'none' && st.visibility !== 'hidden' && parseFloat(st.opacity || '1') > 0.01;
      const inM = !!(scopeEl && scopeEl.contains(c));
      if (inM && isStorySizedCanvas(c, doc)) storyCanvasFound++;
      canvases.push({
        width: Math.round(Math.max(c.width || 0, r.width || 0)),
        height: Math.round(Math.max(c.height || 0, r.height || 0)),
        top: r.top + sy + offsetTop,
        left: r.left + sx + offsetLeft,
        fixed: st.position === 'fixed',
        visible: vis,
        inMain: inM,
        fromSameOriginIframe
      });
    }
  };
  collectCanvasesFromDoc(document, 0, 0, canvasScope, false);
  const nonReaderIframeRe = /(?:recaptcha|hcaptcha|turnstile|youtube\.com|youtu\.be|vimeo\.com|doubleclick|googlesyndication|googleads|facebook\.com|twitter\.com|x\.com|instagram\.com|tiktok\.com|disqus\.com)/i;
  let crossOriginIframe = false;
  for (const fr of document.querySelectorAll('iframe')) {
    const frRect = fr.getBoundingClientRect();
    const frSt = getComputedStyle(fr);
    const frVis = frSt.display !== 'none' && frSt.visibility !== 'hidden' && parseFloat(frSt.opacity || '1') > 0.01;
    const frInChrome = !!(fr.closest && fr.closest('header, footer, nav, aside'));
    const frStorySized = frVis && !frInChrome && frRect.width >= minCanvasW && frRect.height >= 200;
    const frSrc = fr.getAttribute('src') || '';
    try {
      if (frSrc && new URL(frSrc, location.href).origin !== location.origin) {
        if (frStorySized && !nonReaderIframeRe.test(frSrc)) {
          crossOriginIframe = true;
        }
        continue;
      }
      const idoc = fr.contentDocument;
      if (idoc && idoc.body) {
        const sy = window.scrollY || window.pageYOffset || 0;
        const sx = window.scrollX || window.pageXOffset || 0;
        collectCanvasesFromDoc(idoc, frRect.top + sy, frRect.left + sx, idoc.body, true);
        for (const im of idoc.querySelectorAll('img')) {
          const src = im.currentSrc || im.getAttribute('src') || im.getAttribute('data-src') || '';
          if (src) pushItem(src, im, 'img');
        }
      }
    } catch (_) {
      if (frStorySized && !nonReaderIframeRe.test(frSrc)) {
        crossOriginIframe = true;
      }
    }
  }
  if (storyCanvasFound > 0) {
    crossOriginIframe = false;
  }
  const inPageBlobs = {};
  let totalBlobBytes = 0;
  const MAX_TOTAL_BLOB_BYTES = 64 * 1024 * 1024;
  const tokenUrlRe = /(?:^blob:|[?&](?:token|sig|signature|auth|expires|exp|key|hmac|nonce)=)/i;
  for (const it of items) {
    if (!tokenUrlRe.test(it.url) || Object.keys(inPageBlobs).length >= 120 || totalBlobBytes >= MAX_TOTAL_BLOB_BYTES) continue;
    try {
      const resp = await fetch(it.url, { credentials: 'include' });
      if (!resp.ok) continue;
      const buf = await resp.arrayBuffer();
      if (buf.byteLength < 64 || buf.byteLength > 20 * 1024 * 1024 || totalBlobBytes + buf.byteLength > MAX_TOTAL_BLOB_BYTES) continue;
      totalBlobBytes += buf.byteLength;
      const bytes = new Uint8Array(buf);
      let bin = '';
      const step = 0x8000;
      for (let off = 0; off < bytes.length; off += step) {
        bin += String.fromCharCode.apply(null, bytes.subarray(off, off + step));
      }
      inPageBlobs[it.url] = btoa(bin);
    } catch (_) {}
  }
  return JSON.stringify({
    finalUrl: location.href,
    html: document.documentElement ? document.documentElement.outerHTML : '',
    cookies: document.cookie || '',
    items,
    inPageBlobs,
    canvases,
    crossOriginIframe,
    viewportWidth: window.innerWidth || 1080
  });
})"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RetryTiming {
    Production,
    ImmediateForTest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtractionLayer {
    StaticHtml = 1,
    EmbeddedData = 2,
    HiddenApi = 3,
    OffscreenWebView = 4,
    DirectWebView = 5,
}

impl ExtractionLayer {
    #[must_use]
    pub const fn number(self) -> u8 {
        match self {
            Self::StaticHtml => 1,
            Self::EmbeddedData => 2,
            Self::HiddenApi => 3,
            Self::OffscreenWebView => 4,
            Self::DirectWebView => 5,
        }
    }

    #[must_use]
    pub const fn from_number(n: u8) -> Option<Self> {
        match n {
            1 => Some(Self::StaticHtml),
            2 => Some(Self::EmbeddedData),
            3 => Some(Self::HiddenApi),
            4 => Some(Self::OffscreenWebView),
            5 => Some(Self::DirectWebView),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasProbeSummary {
    pub story_canvas_count: usize,
    pub story_img_count: usize,
    pub cross_origin_iframe: bool,
}

impl CanvasProbeSummary {
    #[must_use]
    pub const fn is_canvas_mode(&self) -> bool {
        self.story_canvas_count >= 1 && self.story_img_count < self.story_canvas_count
    }
}

#[derive(Debug, Clone, Default)]
pub struct RenderedPageSnapshot {
    pub final_url: String,
    pub html: String,
    pub dom_skeleton: String,
    pub cookies_header: Option<String>,
    pub images: Vec<VisualImageCandidate>,
    pub in_page_blobs: HashMap<String, Vec<u8>>,
    pub canvas_probe: CanvasProbeSummary,
}

#[async_trait]
pub trait PipelineWebViewBackend: Send + Sync + std::fmt::Debug {
    fn is_available(&self) -> bool;

    async fn render_and_collect(
        &self,
        url: &Url,
        user_agent: &str,
        referer: &Url,
        cookies: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<RenderedPageSnapshot, String>;
}

#[derive(Debug, Default)]
pub struct NoopPipelineWebView;

#[async_trait]
impl PipelineWebViewBackend for NoopPipelineWebView {
    fn is_available(&self) -> bool {
        false
    }

    async fn render_and_collect(
        &self,
        _url: &Url,
        _user_agent: &str,
        _referer: &Url,
        _cookies: Option<&str>,
        _cancel: &CancellationToken,
    ) -> Result<RenderedPageSnapshot, String> {
        Err("offscreen webview unavailable".to_owned())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedChapterPage {
    pub index: usize,
    pub file_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub byte_len: usize,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PipelineOutcome {
    Extracted {
        layer: ExtractionLayer,
        pages: Vec<SavedChapterPage>,
        rounds_used: usize,
    },
    CanvasModeRequired {
        final_url: String,
        probe: CanvasProbeSummary,
        static_images: Vec<String>,
        static_image_positions: Vec<(String, f64)>,
        structural_key: Option<StructuralRuleKey>,
    },
    WebViewOnly {
        url: String,
        reason: String,
        label: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PipelineError {
    #[error("invalid chapter url: {0}")]
    InvalidUrl(String),
    #[error("chapter requires login")]
    LoginRequired,
    #[error("chapter requires payment or subscription")]
    PaidContent,
    #[error("chapter unavailable in this region")]
    RegionRestricted,
    #[error("url is a series overview page, not a chapter")]
    SeriesOverviewPage,
    #[error("extraction cancelled")]
    Cancelled,
    #[error("extraction failed after {rounds} rounds: {detail}")]
    Exhausted { rounds: usize, detail: String },
    #[error("io error: {0}")]
    Io(String),
}

fn is_chrome_or_nav_link_ancestor(el: scraper::ElementRef<'_>) -> bool {
    const BAD_CONTAINER_TOKENS: &[&str] = &[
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
        "fb-comments",
        "nt_comments",
    ];
    for anc in el.ancestors() {
        let Some(tag_el) = anc.value().as_element() else {
            continue;
        };
        let name = tag_el.name();
        if matches!(name, "header" | "footer" | "nav" | "aside") {
            return true;
        }
        let class_low = tag_el.attr("class").unwrap_or("").to_ascii_lowercase();
        let id_low = tag_el.attr("id").unwrap_or("").to_ascii_lowercase();
        if BAD_CONTAINER_TOKENS
            .iter()
            .any(|tok| class_low.contains(tok) || id_low.contains(tok))
        {
            return true;
        }
        let style_low = tag_el.attr("style").unwrap_or("").to_ascii_lowercase();
        if class_low
            .split_whitespace()
            .any(|c| matches!(c, "disp-n" | "hidden" | "d-none"))
            || style_low.contains("display:none")
            || style_low.contains("display: none")
        {
            return true;
        }
        if name == "a"
            && let Some(href) = tag_el.attr("href")
        {
            let h = href.trim().to_ascii_lowercase();
            let is_img_href = looks_like_image_url(&h);
            if !h.is_empty() && !h.starts_with('#') && !h.starts_with("javascript:") && !is_img_href
            {
                return true;
            }
        }
    }
    false
}

#[must_use]
pub fn has_early_canvas_hint(html: &str) -> bool {
    if CANVAS_TAG_RE.is_match(html) || CANVAS_SCRIPT_HINT_RE.is_match(html) {
        return true;
    }
    let low = html.to_ascii_lowercase();
    if low.contains("data-value=")
        && (low.contains("type=\"text/json\"") || low.contains("type='text/json'"))
    {
        return true;
    }
    low.contains("episode-json")
        || low.contains("js-viewer")
        || low.contains("manga-viewer")
        || low.contains("reader-canvas")
        || low.contains("chapter-viewer")
}

#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "extracts img, picture, inline style background, and noscript candidates with chrome filtering"
)]
pub fn extract_layer1_static_html(html: &str, base_url: &Url) -> Vec<VisualImageCandidate> {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    let mut dom_index = 0usize;

    for img in doc.select(&IMG_SEL) {
        if is_chrome_or_nav_link_ancestor(img) {
            continue;
        }
        let val = img.value();
        let class_low = val.attr("class").unwrap_or("").to_ascii_lowercase();
        let style_low = val.attr("style").unwrap_or("").to_ascii_lowercase();
        if class_low
            .split_whitespace()
            .any(|c| matches!(c, "disp-n" | "hidden" | "d-none"))
            || style_low.contains("display:none")
            || style_low.contains("display: none")
        {
            continue;
        }
        let raw_url = val
            .attr("data-src")
            .or_else(|| val.attr("data-original"))
            .or_else(|| val.attr("data-lazy-src"))
            .or_else(|| val.attr("data-echo"))
            .or_else(|| val.attr("data-image"))
            .or_else(|| val.attr("data-img"))
            .or_else(|| val.attr("data-real-src"))
            .or_else(|| val.attr("data-actualsrc"))
            .or_else(|| val.attr("data-ks-lazyload"))
            .or_else(|| val.attr("data-ll-src"))
            .or_else(|| val.attr("data-page"))
            .or_else(|| val.attr("data-cdn"))
            .or_else(|| val.attr("data-url"))
            .or_else(|| val.attr("src"))
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let (chosen, kind) = if let Some(u) = raw_url {
            let k = if val.attr("data-src").is_some()
                || val.attr("data-original").is_some()
                || val.attr("data-lazy-src").is_some()
                || val.attr("data-echo").is_some()
                || val.attr("data-image").is_some()
                || val.attr("data-real-src").is_some()
                || val.attr("data-actualsrc").is_some()
                || val.attr("data-cdn").is_some()
            {
                CandidateSourceKind::DataSrc
            } else {
                CandidateSourceKind::Img
            };
            (Some(u.to_owned()), k)
        } else if let Some(ss) = val.attr("srcset").or_else(|| val.attr("data-srcset")) {
            (best_srcset_url(ss), CandidateSourceKind::Srcset)
        } else {
            (None, CandidateSourceKind::Img)
        };

        if let Some(raw) = chosen
            && let Some(abs) = resolve_http_url(&raw, base_url)
        {
            let mut cand = VisualImageCandidate::from_url(abs, dom_index, kind);
            val.attr("alt").unwrap_or("").clone_into(&mut cand.alt);
            val.attr("class")
                .unwrap_or("")
                .clone_into(&mut cand.class_name);
            val.attr("id")
                .unwrap_or("")
                .clone_into(&mut cand.element_id);
            cand.width = val.attr("width").and_then(|s| s.parse::<u32>().ok());
            cand.height = val.attr("height").and_then(|s| s.parse::<u32>().ok());
            out.push(cand);
            dom_index += 1;
        }
    }

    for source in doc.select(&SOURCE_SEL) {
        if is_chrome_or_nav_link_ancestor(source) {
            continue;
        }
        if let Some(ss) = source
            .value()
            .attr("srcset")
            .or_else(|| source.value().attr("data-srcset"))
            && let Some(raw) = best_srcset_url(ss)
            && let Some(abs) = resolve_http_url(&raw, base_url)
        {
            out.push(VisualImageCandidate::from_url(
                abs,
                dom_index,
                CandidateSourceKind::Picture,
            ));
            dom_index += 1;
        }
    }

    for el in doc.select(&STYLE_BG_SEL) {
        if is_chrome_or_nav_link_ancestor(el) {
            continue;
        }
        let tag_name = el.value().name();
        if matches!(tag_name, "body" | "html") {
            continue;
        }
        if let Some(style) = el.value().attr("style") {
            let style_low = style.to_ascii_lowercase();
            if style_low.contains("repeat") && !style_low.contains("no-repeat") {
                continue;
            }
            for caps in BG_URL_RE.captures_iter(style) {
                if let Some(m) = caps.get(1)
                    && let Some(abs) = resolve_http_url(m.as_str(), base_url)
                {
                    let mut cand = VisualImageCandidate::from_url(
                        abs,
                        dom_index,
                        CandidateSourceKind::BackgroundImage,
                    );
                    el.value()
                        .attr("class")
                        .unwrap_or("")
                        .clone_into(&mut cand.class_name);
                    el.value()
                        .attr("id")
                        .unwrap_or("")
                        .clone_into(&mut cand.element_id);
                    out.push(cand);
                    dom_index += 1;
                }
            }
        }
    }

    for ns in doc.select(&NOSCRIPT_SEL) {
        let inner = ns.inner_html();
        let frag = Html::parse_fragment(&inner);
        for img in frag.select(&IMG_SEL) {
            if let Some(raw) = img
                .value()
                .attr("src")
                .or_else(|| img.value().attr("data-src"))
                && let Some(abs) = resolve_http_url(raw, base_url)
            {
                out.push(VisualImageCandidate::from_url(
                    abs,
                    dom_index,
                    CandidateSourceKind::Noscript,
                ));
                dom_index += 1;
            }
        }
    }

    filter_and_order_candidates(out)
}

#[must_use]
pub fn extract_layer2_embedded_data(html: &str, base_url: &Url) -> Vec<VisualImageCandidate> {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    let mut dom_index = 0usize;

    for script in doc.select(&SCRIPT_SEL) {
        let text = script.text().collect::<String>();
        if text.trim().is_empty() {
            continue;
        }
        let unescaped = text.replace("\\/", "/");
        if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(unescaped.trim()) {
            collect_image_urls_from_json(
                &json_val,
                base_url,
                CandidateSourceKind::EmbeddedJson,
                &mut out,
                &mut dom_index,
            );
        } else {
            for caps in QUOTED_IMG_URL_RE.captures_iter(&unescaped) {
                if let Some(m) = caps.get(1)
                    && let Some(abs) = resolve_http_url(m.as_str(), base_url)
                {
                    out.push(VisualImageCandidate::from_url(
                        abs,
                        dom_index,
                        CandidateSourceKind::EmbeddedJson,
                    ));
                    dom_index += 1;
                }
            }
        }
    }

    filter_and_order_candidates(out)
}

#[must_use]
pub fn discover_layer3_api_urls(html: &str, base_url: &Url) -> Vec<Url> {
    let doc = Html::parse_document(html);
    let mut endpoints = Vec::new();
    let mut seen = HashSet::new();

    for el in doc.select(&API_ATTR_SEL) {
        let val = el.value();
        for attr in ["data-api", "data-chapter-api", "data-pages-url", "href"] {
            if let Some(raw) = val.attr(attr)
                && let Ok(u) = base_url.join(raw.trim())
                && is_same_origin(&u, base_url)
                && seen.insert(u.as_str().to_owned())
            {
                endpoints.push(u);
            }
        }
    }

    for script in doc.select(&SCRIPT_SEL) {
        let text = script.text().collect::<String>().replace("\\/", "/");
        for caps in API_ENDPOINT_RE.captures_iter(&text) {
            if let Some(m) = caps.get(1)
                && let Ok(u) = base_url.join(m.as_str().trim())
                && is_same_origin(&u, base_url)
                && !looks_like_static_asset(u.path())
                && seen.insert(u.as_str().to_owned())
            {
                endpoints.push(u);
                if endpoints.len() >= 6 {
                    return endpoints;
                }
            }
        }
    }
    endpoints
}

pub async fn extract_layer3_hidden_api(
    client: &Client,
    html: &str,
    base_url: &Url,
    user_agent: &str,
    cookies: Option<&str>,
    cancel: &CancellationToken,
) -> Vec<VisualImageCandidate> {
    let endpoints = discover_layer3_api_urls(html, base_url);
    if endpoints.is_empty() || cancel.is_cancelled() {
        return Vec::new();
    }
    let mut set = tokio::task::JoinSet::new();
    for (idx, api_url) in endpoints.into_iter().enumerate() {
        let client_c = client.clone();
        let ref_c = base_url.as_str().to_owned();
        let ua_c = user_agent.to_owned();
        let cookie_c = cookies.map(str::to_owned);
        let cancel_c = cancel.clone();
        set.spawn(async move {
            if cancel_c.is_cancelled() {
                return (idx, api_url, None);
            }
            let mut req = client_c
                .get(api_url.as_str())
                .header(USER_AGENT, ua_c)
                .header(REFERER, ref_c)
                .header(ACCEPT, "application/json, text/plain, */*")
                .timeout(Duration::from_secs(LAYER3_API_FETCH_TIMEOUT_SECS));
            if let Some(c) = cookie_c
                && !c.trim().is_empty()
            {
                req = req.header(COOKIE, c);
            }
            let send_fut = req.send();
            let resp = tokio::select! {
                biased;
                () = cancel_c.cancelled() => return (idx, api_url, None),
                res = send_fut => match res {
                    Ok(r) if r.status().is_success() => r,
                    _ => return (idx, api_url, None),
                },
            };
            let body = tokio::select! {
                biased;
                () = cancel_c.cancelled() => return (idx, api_url, None),
                res = resp.text() => match res {
                    Ok(t) => t,
                    Err(_) => return (idx, api_url, None),
                },
            };
            let parsed = serde_json::from_str::<serde_json::Value>(body.trim()).ok();
            (idx, api_url, parsed)
        });
    }
    let mut collected: Vec<(usize, Url, serde_json::Value)> = Vec::new();
    while let Some(joined) = set.join_next().await {
        if let Ok((idx, api_url, Some(val))) = joined {
            collected.push((idx, api_url, val));
        }
    }
    collected.sort_by_key(|(idx, _, _)| *idx);
    let mut out = Vec::new();
    let mut dom_index = 0usize;
    for (_, api_url, json_val) in collected {
        collect_image_urls_from_json(
            &json_val,
            &api_url,
            CandidateSourceKind::HiddenApi,
            &mut out,
            &mut dom_index,
        );
        if out.len() >= 2 {
            break;
        }
    }

    filter_and_order_candidates(out)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "orchestrates 5-layer extraction cascade, 3-round retry memory, validation, and rule cache"
)]
pub async fn run_chapter_image_pipeline(
    client: &Client,
    webview: &dyn PipelineWebViewBackend,
    rule_store: Option<&dyn StructuralRuleStore>,
    chapter_url_raw: &str,
    staging_dir: &Path,
    cookies: Option<&str>,
    timing: RetryTiming,
    cancel: &CancellationToken,
) -> Result<PipelineOutcome, PipelineError> {
    let chapter_url =
        Url::parse(chapter_url_raw.trim()).map_err(|e| PipelineError::InvalidUrl(e.to_string()))?;
    if !matches!(chapter_url.scheme(), "http" | "https") {
        return Err(PipelineError::InvalidUrl(
            "only http and https urls are supported".to_owned(),
        ));
    }

    let mut failed_image_urls: HashSet<String> = HashSet::new();
    let mut failed_layer_sigs: HashSet<(u8, String)> = HashSet::new();
    let mut last_error_detail = String::from("no valid chapter pages found");
    let pipeline_started = std::time::Instant::now();
    let pipeline_budget = Duration::from_secs(CHAPTER_PIPELINE_HARD_TIMEOUT_SECS);

    for round in 0..MAX_RETRY_ROUNDS {
        if cancel.is_cancelled() {
            return Err(PipelineError::Cancelled);
        }
        if pipeline_started.elapsed() >= pipeline_budget {
            "chapter extraction timed out".clone_into(&mut last_error_detail);
            break;
        }
        if round > 0 && timing == RetryTiming::Production {
            let delay_ms = RETRY_BACKOFF_MS
                .get(round.saturating_sub(1))
                .copied()
                .unwrap_or(2000);
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }
        let ua = ROTATING_USER_AGENTS[round % ROTATING_USER_AGENTS.len()];
        let (html_opt, effective_url) =
            match fetch_chapter_html(client, &chapter_url, ua, cookies, cancel).await {
                Ok((h, final_u)) => (Some(h), final_u),
                Err(
                    e @ (PipelineError::Cancelled
                    | PipelineError::LoginRequired
                    | PipelineError::PaidContent
                    | PipelineError::RegionRestricted),
                ) => {
                    return Err(e);
                }
                Err(e) => {
                    last_error_detail = e.to_string();
                    (None, chapter_url.clone())
                }
            };

        let skeleton = html_opt
            .as_deref()
            .map(compute_compact_dom_skeleton)
            .unwrap_or_default();
        let structural_key =
            StructuralRuleKey::from_url_and_structure(&effective_url, &skeleton, "chapter_v1");

        let cached_layer = match (rule_store, &structural_key) {
            (Some(store), Some(key)) if round == 0 => store
                .get(key)
                .await
                .and_then(|e| ExtractionLayer::from_number(e.winning_layer)),
            _ => None,
        };

        let mut cached_early_snap: Option<RenderedPageSnapshot> = None;
        let early_canvas = html_opt.as_deref().is_some_and(has_early_canvas_hint);
        if early_canvas
            && webview.is_available()
            && let Ok(snap) = webview
                .render_and_collect(&chapter_url, ua, &chapter_url, cookies, cancel)
                .await
        {
            if snap.canvas_probe.cross_origin_iframe {
                tracing::warn!(
                    target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                    "cross-origin canvas iframe detected, falling back directly to direct webview"
                );
                return Ok(PipelineOutcome::WebViewOnly {
                    url: chapter_url.to_string(),
                    reason: "cross_origin_canvas_iframe".to_owned(),
                    label: "WebView, no offline",
                });
            }
            if snap.canvas_probe.is_canvas_mode() {
                tracing::info!(
                    target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                    story_canvases = snap.canvas_probe.story_canvas_count,
                    story_imgs = snap.canvas_probe.story_img_count,
                    "early canvas hint confirmed canvas mode in layer 4"
                );
                let filtered_imgs = filter_and_order_candidates(snap.images);
                let static_imgs = filtered_imgs.iter().map(|i| i.url.clone()).collect();
                let static_pos = filtered_imgs
                    .iter()
                    .filter(|i| i.width.unwrap_or(0) >= 240 && i.height.unwrap_or(0) >= 200)
                    .map(|i| (i.url.clone(), i.top.unwrap_or(0.0)))
                    .collect();
                return Ok(PipelineOutcome::CanvasModeRequired {
                    final_url: if snap.final_url.is_empty() {
                        chapter_url.to_string()
                    } else {
                        snap.final_url
                    },
                    probe: snap.canvas_probe,
                    static_images: static_imgs,
                    static_image_positions: static_pos,
                    structural_key,
                });
            }
            cached_early_snap = Some(snap);
        }

        let layer_order = build_layer_order(cached_layer);
        let hints = html_opt
            .as_deref()
            .map(|h| extract_page_metadata_hints(h, &effective_url))
            .unwrap_or_default();

        for layer in layer_order {
            if cancel.is_cancelled() {
                return Err(PipelineError::Cancelled);
            }
            if pipeline_started.elapsed() >= pipeline_budget {
                "chapter extraction timed out".clone_into(&mut last_error_detail);
                break;
            }
            let (raw_candidates, effective_cookies, in_page_blobs, effective_hints) = match layer {
                ExtractionLayer::StaticHtml => {
                    let Some(html) = html_opt.as_deref() else {
                        continue;
                    };
                    (
                        extract_layer1_static_html(html, &effective_url),
                        cookies.map(str::to_owned),
                        HashMap::new(),
                        hints.clone(),
                    )
                }
                ExtractionLayer::EmbeddedData => {
                    let Some(html) = html_opt.as_deref() else {
                        continue;
                    };
                    (
                        extract_layer2_embedded_data(html, &effective_url),
                        cookies.map(str::to_owned),
                        HashMap::new(),
                        hints.clone(),
                    )
                }
                ExtractionLayer::HiddenApi => {
                    let Some(html) = html_opt.as_deref() else {
                        continue;
                    };
                    (
                        extract_layer3_hidden_api(
                            client,
                            html,
                            &effective_url,
                            ua,
                            cookies,
                            cancel,
                        )
                        .await,
                        cookies.map(str::to_owned),
                        HashMap::new(),
                        hints.clone(),
                    )
                }
                ExtractionLayer::OffscreenWebView => {
                    if !webview.is_available() {
                        continue;
                    }
                    let snap_res = if let Some(s) = cached_early_snap.take() {
                        Ok(s)
                    } else {
                        webview
                            .render_and_collect(&chapter_url, ua, &chapter_url, cookies, cancel)
                            .await
                    };
                    match snap_res {
                        Ok(snap) => {
                            if snap.canvas_probe.cross_origin_iframe {
                                tracing::warn!(
                                    target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                                    "cross-origin canvas iframe detected in layer 4, switching to layer 5"
                                );
                                return Ok(PipelineOutcome::WebViewOnly {
                                    url: chapter_url.to_string(),
                                    reason: "cross_origin_canvas_iframe".to_owned(),
                                    label: "WebView, no offline",
                                });
                            }
                            if snap.canvas_probe.is_canvas_mode() {
                                tracing::info!(
                                    target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                                    story_canvases = snap.canvas_probe.story_canvas_count,
                                    story_imgs = snap.canvas_probe.story_img_count,
                                    "layer 4 detected canvas mode"
                                );
                                let filtered_imgs = filter_and_order_candidates(snap.images);
                                let static_imgs =
                                    filtered_imgs.iter().map(|i| i.url.clone()).collect();
                                let static_pos = filtered_imgs
                                    .iter()
                                    .filter(|i| {
                                        i.width.unwrap_or(0) >= 240 && i.height.unwrap_or(0) >= 200
                                    })
                                    .map(|i| (i.url.clone(), i.top.unwrap_or(0.0)))
                                    .collect();
                                return Ok(PipelineOutcome::CanvasModeRequired {
                                    final_url: if snap.final_url.is_empty() {
                                        chapter_url.to_string()
                                    } else {
                                        snap.final_url
                                    },
                                    probe: snap.canvas_probe,
                                    static_images: static_imgs,
                                    static_image_positions: static_pos,
                                    structural_key,
                                });
                            }
                            if !snap.html.is_empty() {
                                check_html_access_gate(&snap.html)?;
                            }
                            let filtered = filter_and_order_candidates(snap.images);
                            let rendered_hints = if snap.html.is_empty() {
                                hints.clone()
                            } else {
                                extract_page_metadata_hints(&snap.html, &chapter_url)
                            };
                            (
                                filtered,
                                snap.cookies_header.or_else(|| cookies.map(str::to_owned)),
                                snap.in_page_blobs,
                                rendered_hints,
                            )
                        }
                        Err(e) => {
                            last_error_detail = e;
                            continue;
                        }
                    }
                }
                ExtractionLayer::DirectWebView => continue,
            };

            let candidates: Vec<VisualImageCandidate> = raw_candidates
                .into_iter()
                .filter(|c| !failed_image_urls.contains(&normalize_compare_url(&c.url)))
                .take(MAX_PAGES_PER_CHAPTER)
                .collect();

            if candidates.is_empty() {
                continue;
            }
            let sig = fingerprint_candidates(&candidates);
            if failed_layer_sigs.contains(&(layer.number(), sig.clone())) {
                continue;
            }

            let round_dir = staging_dir.join(format!("r{}_l{}", round, layer.number()));
            let _ = std::fs::remove_dir_all(&round_dir);
            std::fs::create_dir_all(&round_dir).map_err(|e| PipelineError::Io(e.to_string()))?;

            let (saved, failed_urls) = download_and_validate_pages(
                client,
                &candidates,
                &in_page_blobs,
                &chapter_url,
                ua,
                effective_cookies.as_deref(),
                &round_dir,
                cancel,
            )
            .await?;

            for fu in &failed_urls {
                failed_image_urls.insert(normalize_compare_url(fu));
            }

            let dims: Vec<(u32, u32)> = saved.iter().map(|p| (p.width, p.height)).collect();
            let saved_candidates: Vec<VisualImageCandidate> = saved
                .iter()
                .filter_map(|p| candidates.get(p.index).cloned())
                .collect();

            match evaluate_cover_only(&saved_candidates, &dims, &effective_hints, &chapter_url) {
                CoverCheckOutcome::SeriesOverviewPage { .. } => {
                    let _ = std::fs::remove_dir_all(&round_dir);
                    return Err(PipelineError::SeriesOverviewPage);
                }
                CoverCheckOutcome::CoverOnly { reason } => {
                    let _ = std::fs::remove_dir_all(&round_dir);
                    failed_layer_sigs.insert((layer.number(), sig));
                    last_error_detail = reason;
                    continue;
                }
                CoverCheckOutcome::ValidChapterPages => {}
            }

            let all_loaded = !saved.is_empty() && failed_urls.is_empty();
            let reasonable_partial = saved.len() >= 2 && failed_urls.len() * 4 <= candidates.len();
            if all_loaded || reasonable_partial {
                let published = finalize_round_pages(&round_dir, staging_dir, saved)?;
                if let (Some(store), Some(key)) = (rule_store, &structural_key) {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
                    store
                        .upsert(StructuralRuleEntry {
                            structural_key: key.as_str().to_owned(),
                            winning_layer: layer.number(),
                            canvas_method_hint: None,
                            hit_count: 1,
                            updated_at: now,
                        })
                        .await;
                }
                tracing::info!(
                    target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
                    winning_layer = layer.number(),
                    pages = published.len(),
                    rounds_used = round + 1,
                    "chapter extraction succeeded"
                );
                return Ok(PipelineOutcome::Extracted {
                    layer,
                    pages: published,
                    rounds_used: round + 1,
                });
            }

            let _ = std::fs::remove_dir_all(&round_dir);
            failed_layer_sigs.insert((layer.number(), sig));
            last_error_detail = format!(
                "layer {} decoded {} of {} pages",
                layer.number(),
                saved.len(),
                candidates.len()
            );
            if let (Some(store), Some(key)) = (rule_store, &structural_key)
                && cached_layer == Some(layer)
            {
                store.invalidate(key).await;
            }
        }
    }

    tracing::warn!(
        target_url = %redact_url_for_diagnostics(chapter_url.as_str()),
        detail = %last_error_detail,
        "all extraction layers failed after max retries, falling back to layer 5 direct webview"
    );
    Ok(PipelineOutcome::WebViewOnly {
        url: chapter_url.to_string(),
        reason: last_error_detail,
        label: "WebView, no offline",
    })
}

fn build_layer_order(cached: Option<ExtractionLayer>) -> Vec<ExtractionLayer> {
    let base = [
        ExtractionLayer::StaticHtml,
        ExtractionLayer::EmbeddedData,
        ExtractionLayer::HiddenApi,
        ExtractionLayer::OffscreenWebView,
    ];
    let mut order = Vec::with_capacity(base.len());
    if let Some(c) = cached
        && c != ExtractionLayer::DirectWebView
    {
        order.push(c);
    }
    for l in base {
        if !order.contains(&l) {
            order.push(l);
        }
    }
    order
}

async fn fetch_chapter_html(
    client: &Client,
    url: &Url,
    ua: &str,
    cookies: Option<&str>,
    cancel: &CancellationToken,
) -> Result<(String, Url), PipelineError> {
    if cancel.is_cancelled() {
        return Err(PipelineError::Cancelled);
    }
    let mut req = client
        .get(url.as_str())
        .header(USER_AGENT, ua)
        .header(REFERER, url.as_str())
        .header(ACCEPT, "text/html,application/xhtml+xml,*/*;q=0.8")
        .timeout(Duration::from_secs(CHAPTER_HTML_FETCH_TIMEOUT_SECS));
    if let Some(c) = cookies
        && !c.trim().is_empty()
    {
        req = req.header(COOKIE, c);
    }
    let resp = req.send().await.map_err(|e| PipelineError::Exhausted {
        rounds: 1,
        detail: e.to_string(),
    })?;
    let status = resp.status().as_u16();
    if status == 401 {
        return Err(PipelineError::LoginRequired);
    }
    if status == 402 {
        return Err(PipelineError::PaidContent);
    }
    if !resp.status().is_success() {
        return Err(PipelineError::Exhausted {
            rounds: 1,
            detail: format!("http status {status}"),
        });
    }
    let final_url = resp.url().clone();
    let html = resp.text().await.map_err(|e| PipelineError::Exhausted {
        rounds: 1,
        detail: e.to_string(),
    })?;
    check_html_access_gate(&html)?;
    Ok((html, final_url))
}

fn check_html_access_gate(html: &str) -> Result<(), PipelineError> {
    let low = html.to_ascii_lowercase();
    let has_password_input = low.contains("type=\"password\"") || low.contains("type='password'");
    let has_login_wall = has_password_input
        && (low.contains("sign in to read")
            || low.contains("log in to read")
            || low.contains("login required")
            || low.len() < 4000);
    if has_login_wall {
        return Err(PipelineError::LoginRequired);
    }
    if low.contains("unlock with coins")
        || low.contains("purchase this chapter")
        || low.contains("paid chapter")
        || low.contains("class=\"paywall\"")
    {
        return Err(PipelineError::PaidContent);
    }
    if low.contains("not available in your location")
        || low.contains("in your location are available on our partner")
        || low.contains("not available in your country")
        || low.contains("not available in your region")
    {
        return Err(PipelineError::RegionRestricted);
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "bounded concurrent page downloader with referer, cookie, and decode validation"
)]
async fn download_and_validate_pages(
    client: &Client,
    candidates: &[VisualImageCandidate],
    in_page_blobs: &HashMap<String, Vec<u8>>,
    referer_url: &Url,
    ua: &str,
    cookies: Option<&str>,
    dest_dir: &Path,
    cancel: &CancellationToken,
) -> Result<(Vec<SavedChapterPage>, Vec<String>), PipelineError> {
    let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_IMAGE_DOWNLOADS));
    let mut join_set = tokio::task::JoinSet::new();

    for (idx, cand) in candidates.iter().enumerate() {
        let client_c = client.clone();
        let sem_c = Arc::clone(&sem);
        let url_c = cand.url.clone();
        let ref_c = referer_url.as_str().to_owned();
        let ua_c = ua.to_owned();
        let cookie_c = cookies.map(str::to_owned);
        let dir_c = dest_dir.to_path_buf();
        let cancel_c = cancel.clone();
        let blob_opt = in_page_blobs
            .get(&cand.url)
            .or_else(|| in_page_blobs.get(&normalize_compare_url(&cand.url)))
            .cloned();

        join_set.spawn(async move {
            let Ok(_permit) = sem_c.acquire().await else {
                return (idx, url_c, None);
            };
            if cancel_c.is_cancelled() {
                return (idx, url_c, None);
            }
            let bytes_opt = if let Some(b) = blob_opt {
                Some(b)
            } else {
                fetch_valid_image_with_retry(
                    &client_c,
                    &url_c,
                    &ref_c,
                    &ua_c,
                    cookie_c.as_deref(),
                    &cancel_c,
                )
                .await
            };
            let Some(bytes) = bytes_opt else {
                return (idx, url_c, None);
            };
            let Some((w, h, ext)) = validate_decoded_image_bytes(&bytes) else {
                return (idx, url_c, None);
            };
            let file_path = dir_c.join(format!("{:03}.{ext}", idx + 1));
            if std::fs::write(&file_path, &bytes).is_err() {
                return (idx, url_c, None);
            }
            (
                idx,
                url_c,
                Some(SavedChapterPage {
                    index: idx,
                    file_path,
                    width: w,
                    height: h,
                    byte_len: bytes.len(),
                }),
            )
        });
    }

    let mut saved = Vec::new();
    let mut failed = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok((_idx, url, page_opt)) = res {
            if let Some(p) = page_opt {
                saved.push(p);
            } else {
                failed.push(url);
            }
        }
    }
    saved.sort_by_key(|p| p.index);
    Ok((saved, failed))
}

async fn fetch_valid_image_with_retry(
    client: &Client,
    img_url: &str,
    referer: &str,
    ua: &str,
    cookies: Option<&str>,
    cancel: &CancellationToken,
) -> Option<Vec<u8>> {
    for attempt in 0..2 {
        if cancel.is_cancelled() {
            return None;
        }
        let mut req = client
            .get(img_url)
            .header(USER_AGENT, ua)
            .header(ACCEPT, "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
            .timeout(Duration::from_secs(IMAGE_DOWNLOAD_TIMEOUT_SECS));
        if attempt == 0 {
            req = req.header(REFERER, referer);
        } else if let Ok(parsed) = Url::parse(img_url)
            && let Some(host) = parsed.host_str()
        {
            req = req.header(REFERER, format!("{}://{host}/", parsed.scheme()));
        }
        if let Some(c) = cookies
            && !c.trim().is_empty()
        {
            req = req.header(COOKIE, c);
        }
        let Ok(resp) = req.send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        if let Some(ct) = resp.headers().get(reqwest::header::CONTENT_TYPE)
            && let Ok(ct_s) = ct.to_str()
        {
            let ct_low = ct_s.to_ascii_lowercase();
            if ct_low.contains("text/html")
                || ct_low.contains("application/json")
                || ct_low.contains("text/plain")
            {
                continue;
            }
        }
        let Ok(bytes) = resp.bytes().await else {
            continue;
        };
        if validate_decoded_image_bytes(&bytes).is_some() {
            return Some(bytes.to_vec());
        }
    }
    None
}

#[must_use]
pub fn validate_decoded_image_bytes(bytes: &[u8]) -> Option<(u32, u32, &'static str)> {
    if bytes.len() < MIN_VALID_IMAGE_BYTES {
        return None;
    }
    let fmt = image::guess_format(bytes).ok()?;
    let decoded = image::load_from_memory_with_format(bytes, fmt).ok()?;
    let w = decoded.width();
    let h = decoded.height();
    if w <= 1 || h <= 1 || (w < 80 && h < 80) {
        return None;
    }
    let ext = match fmt {
        image::ImageFormat::Png => "png",
        image::ImageFormat::WebP => "webp",
        image::ImageFormat::Gif => "gif",
        image::ImageFormat::Bmp => "bmp",
        _ => "jpg",
    };
    Some((w, h, ext))
}

fn finalize_round_pages(
    round_dir: &Path,
    staging_dir: &Path,
    saved: Vec<SavedChapterPage>,
) -> Result<Vec<SavedChapterPage>, PipelineError> {
    let mut final_pages = Vec::with_capacity(saved.len());
    for (seq, page) in saved.into_iter().enumerate() {
        let ext = page
            .file_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("jpg");
        let target = staging_dir.join(format!("{:03}.{ext}", seq + 1));
        std::fs::rename(&page.file_path, &target).map_err(|e| PipelineError::Io(e.to_string()))?;
        final_pages.push(SavedChapterPage {
            index: seq,
            file_path: target,
            width: page.width,
            height: page.height,
            byte_len: page.byte_len,
        });
    }
    let _ = std::fs::remove_dir_all(round_dir);
    Ok(final_pages)
}

fn collect_image_urls_from_json(
    val: &serde_json::Value,
    base_url: &Url,
    kind: CandidateSourceKind,
    out: &mut Vec<VisualImageCandidate>,
    dom_index: &mut usize,
) {
    match val {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if looks_like_image_url(trimmed)
                && let Some(abs) = resolve_http_url(trimmed, base_url)
            {
                out.push(VisualImageCandidate::from_url(abs, *dom_index, kind));
                *dom_index += 1;
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_image_urls_from_json(item, base_url, kind, out, dom_index);
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                collect_image_urls_from_json(v, base_url, kind, out, dom_index);
            }
        }
        _ => {}
    }
}

fn best_srcset_url(srcset: &str) -> Option<String> {
    srcset
        .split(',')
        .filter_map(|part| part.split_whitespace().next())
        .rfind(|u| !u.is_empty())
        .map(str::to_owned)
}

fn resolve_http_url(raw: &str, base: &Url) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") || trimmed.starts_with("javascript:") {
        return None;
    }
    let resolved = base.join(trimmed).ok()?;
    matches!(resolved.scheme(), "http" | "https").then(|| resolved.to_string())
}

fn is_same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn looks_like_image_url(raw: &str) -> bool {
    let low = raw.to_ascii_lowercase();
    let without_q = low.split('?').next().unwrap_or(&low);
    [".jpg", ".jpeg", ".png", ".webp", ".gif", ".avif", ".bmp"]
        .iter()
        .any(|ext| without_q.ends_with(ext))
}

fn looks_like_static_asset(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    [
        ".js", ".css", ".png", ".jpg", ".jpeg", ".webp", ".svg", ".ico", ".woff", ".woff2",
    ]
    .iter()
    .any(|ext| low.ends_with(ext))
}

fn compute_compact_dom_skeleton(html: &str) -> String {
    let doc = Html::parse_document(html);
    let mut parts = Vec::new();
    for sel_str in ["main", "article", "section", "canvas", "picture"] {
        if let Ok(sel) = Selector::parse(sel_str) {
            let cnt = doc.select(&sel).count();
            if cnt > 0 {
                parts.push(format!("{sel_str}:{}", cnt.min(9)));
            }
        }
    }
    parts.join("|")
}

fn fingerprint_candidates(cands: &[VisualImageCandidate]) -> String {
    let mut hasher = Sha256::new();
    for c in cands {
        hasher.update(normalize_compare_url(&c.url).as_bytes());
        hasher.update(b"\n");
    }
    let d = hasher.finalize();
    format!(
        "{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        d[0], d[1], d[2], d[3], d[4], d[5]
    )
}

#[must_use]
pub fn build_canvas_hint_entry(
    key: &StructuralRuleKey,
    hint: CanvasMethodHint,
) -> StructuralRuleEntry {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
    StructuralRuleEntry {
        structural_key: key.as_str().to_owned(),
        winning_layer: ExtractionLayer::OffscreenWebView.number(),
        canvas_method_hint: Some(hint),
        hit_count: 1,
        updated_at: now,
    }
}
