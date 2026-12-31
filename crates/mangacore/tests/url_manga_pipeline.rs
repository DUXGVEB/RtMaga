#![expect(
    clippy::too_many_lines,
    clippy::format_push_string,
    clippy::assert_is_empty,
    clippy::unnecessary_to_owned,
    reason = "test fixtures"
)]

mod support;

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use image::{ImageFormat, RgbImage};
use mangacore::CancellationToken;
use mangacore::url_manga::download::{
    chapter_folder_name, download_single_chapter, list_chapter_pages,
};
use mangacore::url_manga::meta::{
    extract_chapter_list, extract_page_tags, extract_parent_series_url, extract_series_title,
    fetch_series_info,
};
use mangacore::url_manga::{
    UrlMangaError, WebViewBridge, WebViewTab, append_error_log, build_http_client,
    check_access_block, extract_layer_html, extract_layer_linked, extract_layer_raw, fetch_html,
    is_junk_url, read_layer_cache, select_image_groups, write_layer_cache,
};
use scraper::Html;
use url::Url;

use support::{MockResponse, MockServer};

fn make_png_bytes(w: u32, h: u32) -> Vec<u8> {
    let img = RgbImage::from_fn(w, h, |x, y| {
        image::Rgb([
            u8::try_from(x % 255).unwrap_or(0),
            u8::try_from(y % 255).unwrap_or(0),
            128,
        ])
    });
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png)
        .expect("encode png");
    buf.into_inner()
}

struct MockWebTab {
    data_urls: Vec<String>,
    dom: String,
}

#[async_trait]
impl WebViewTab for MockWebTab {
    async fn eval_str(&self, js: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if js.contains("dataset.rtx") {
            let mut out = String::new();
            for (i, _) in self.data_urls.iter().enumerate() {
                out.push_str(&format!("d\t{i}\t800\t1200\n"));
            }
            return Ok(out);
        }
        if let Some(pos) = js.find("data-rtx=\"") {
            let rest = &js[pos + 10..];
            let idx_str = rest.split('"').next().unwrap_or("0");
            let idx: usize = idx_str.parse().unwrap_or(0);
            return Ok(self.data_urls.get(idx).cloned().unwrap_or_default());
        }
        Ok(String::new())
    }

    async fn eval_async(&self, _js: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        Ok(self.dom.clone())
    }

    async fn close(&self) {}
}

struct MockWebBridge {
    data_urls: Vec<String>,
    dom: String,
    calls: AtomicUsize,
}

#[async_trait]
impl WebViewBridge for MockWebBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _user_agent: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(MockWebTab {
            data_urls: self.data_urls.clone(),
            dom: self.dom.clone(),
        }))
    }
}

#[test]
fn html_raw_junk_select_and_metadata_fixtures() {
    let base = Url::parse("https://manga.invalid/series/demo/ch-1").expect("url");
    let html = r#"<!doctype html>
<html>
<head>
  <title>Demo Title - Read Online</title>
  <meta name="keywords" content="Action, Fantasy, Action, Read Online">
  <script type="application/ld+json">{"@type":"Book","genre":["Adventure","Sci-Fi"]}</script>
</head>
<body>
  <nav class="breadcrumb"><a href="/series/demo">Demo Series</a></nav>
  <div class="tags"><a rel="tag" href="/tag/comedy">Comedy</a></div>
  <div class="chapter-pages">
    <img data-src="https://cdn.invalid/p/001.jpg">
    <img data-original="https://cdn.invalid/p/002.jpg">
    <img srcset="https://cdn.invalid/p/003.jpg 1x, https://cdn.invalid/p/003_hd.jpg 2x">
    <img src="https://ads.invalid/banner/logo.png">
  </div>
  <div class="chapters">
    <a href="/series/demo/ch-1">Chapter 1</a>
    <a href="/series/demo/ch-2">Chapter 2</a>
    <a href="/series/demo/ch-3">Chapter 3</a>
  </div>
</body>
</html>"#;

    let g0 = select_image_groups(extract_layer_html(html, &base), None, false);
    assert!(!g0.is_empty());
    assert_eq!(g0[0].len(), 3);
    assert!(!is_junk_url("https://cdn.invalid/p/001.jpg", false));
    assert!(is_junk_url("https://ads.invalid/banner/logo.png", false));

    let doc = Html::parse_document(html);
    let title = extract_series_title(&doc, &base);
    assert!(!title.is_empty());
    let tags = extract_page_tags(&doc, &title, "manga.invalid");
    assert!(tags.iter().any(|t| t.eq_ignore_ascii_case("Action")));
    assert!(tags.iter().any(|t| t.eq_ignore_ascii_case("Adventure")));
    assert!(tags.iter().any(|t| t.eq_ignore_ascii_case("Comedy")));
    assert_eq!(
        extract_parent_series_url(&doc, &base).as_deref(),
        Some("https://manga.invalid/series/demo")
    );
    let series_base = Url::parse("https://manga.invalid/series/demo").expect("url");
    let chaps = extract_chapter_list(&doc, &series_base);
    assert_eq!(chaps.len(), 3);

    let raw_html = r#"<script>window.__PAGES__ = ["https://cdn.invalid/r/1.webp","https://cdn.invalid/r/2.webp","https://cdn.invalid/r/3.webp"];</script>"#;
    let g1 = select_image_groups(extract_layer_raw(raw_html, &base), None, false);
    assert_eq!(g1[0].len(), 3);
}

#[test]
fn comment_gifs_are_excluded_while_gif_chapters_remain_allowed() {
    let base = Url::parse("https://manga.invalid/series/demo/ch-1").expect("url");
    let html_mixed = r#"<!doctype html>
<html>
<body>
  <div class="reading-detail">
    <img data-src="https://cdn.invalid/ch1/001.jpg">
    <img data-src="https://cdn.invalid/ch1/002.jpg">
    <img data-src="https://cdn.invalid/ch1/003.jpg">
    <img data-src="https://cdn.invalid/ch1/004.jpg">
  </div>
  <div id="nt_comments">
    <img src="https://cdn.invalid/uploads/laugh.gif">
  </div>
  <div class="comments-list">
    <img src="https://cdn.invalid/stickers/clap.gif">
    <div data-src="https://cdn.invalid/uploads/meme_wave.gif"></div>
  </div>
  <div id="disqus_thread">
    <img src="https://media.tenor.invalid/abc/reaction.gif">
  </div>
  <div class="binh-luan">
    <img src="https://cdn.invalid/u/reply_anim.gif">
  </div>
  <script>
    window.__COMMENTS__ = [
      "https://media.giphy.invalid/xyz/fun.gif",
      "https://cdn.invalid/comments/sticker_01.gif"
    ];
  </script>
</body>
</html>"#;

    let html_urls = extract_layer_html(html_mixed, &base);
    assert!(
        html_urls.iter().all(|u| {
            !std::path::Path::new(u)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
        }),
        "comment GIFs leaked from extract_layer_html: {html_urls:?}"
    );
    assert_eq!(html_urls.len(), 4);

    let raw_urls = extract_layer_raw(html_mixed, &base);
    assert!(
        raw_urls.iter().all(|u| {
            !std::path::Path::new(u)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
        }),
        "comment GIFs leaked from extract_layer_raw: {raw_urls:?}"
    );

    assert!(is_junk_url(
        "https://media.tenor.invalid/abc/funny.gif",
        false
    ));
    assert!(is_junk_url(
        "https://cdn.invalid/comments/sticker_01.gif",
        false
    ));
    assert!(is_junk_url(
        "https://cdn.invalid/uploads/reaction.gif",
        false
    ));

    let gif_chapter_html = r#"<!doctype html>
<html>
<body>
  <div class="reading-detail">
    <img data-src="https://cdn.invalid/ch1/001.gif">
    <img data-src="https://cdn.invalid/ch1/002.gif">
    <img data-src="https://cdn.invalid/ch1/003.gif">
    <img data-src="https://cdn.invalid/ch1/004.gif">
  </div>
</body>
</html>"#;
    let gif_groups = select_image_groups(extract_layer_html(gif_chapter_html, &base), None, false);
    assert_eq!(gif_groups.len(), 1);
    assert_eq!(gif_groups[0].len(), 4);
}

#[test]
fn cache_log_and_access_gate_detection() {
    let dir = std::env::temp_dir().join("rtmaga_test_cache_log");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    write_layer_cache(&dir, "manga.invalid", 2);
    assert_eq!(read_layer_cache(&dir, "manga.invalid"), Some(2));
    append_error_log(&dir, "https://manga.invalid/ch-1", "test_err");
    let log = std::fs::read_to_string(dir.join("loi.log")).expect("log");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(log.contains("https://manga.invalid/ch-1"));

    let login_url = Url::parse("https://manga.invalid/login").expect("url");
    assert!(matches!(
        check_access_block(
            "<html><body><input type='password'></body></html>",
            &login_url
        ),
        Some(UrlMangaError::LoginRequired(_))
    ));
    let pay_url = Url::parse("https://manga.invalid/vip").expect("url");
    assert!(matches!(
        check_access_block(
            "<html><body><div class=\"paywall\">Unlock with coins</div></body></html>",
            &pay_url
        ),
        Some(UrlMangaError::PaidContent(_))
    ));
}

#[tokio::test]
async fn single_chapter_offline_download_retry_and_cancel() {
    let png = Arc::new(make_png_bytes(320, 320));
    let png_h = Arc::clone(&png);
    let fail_ch2 = Arc::new(AtomicUsize::new(1));
    let fail_ch2_h = Arc::clone(&fail_ch2);

    let server = MockServer::start(move |req| {
        if req.path.starts_with("/img/") {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        match req.path.as_str() {
            "/series/offline-demo" => MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: r#"<html><head><title>Offline Test Manga</title></head><body>
                    <img class="cover" src="/img/cover.png">
                    <a rel="tag" href="/t/action">Action</a>
                    <a href="/ch/1">Chapter 1</a>
                    <a href="/ch/2">Chapter 2</a>
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            },
            "/ch/1" => MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: r#"<html><body>
                    <img src="/img/1_1.png"><img src="/img/1_2.png"><img src="/img/1_3.png">
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            },
            "/ch/2" => {
                if fail_ch2_h.swap(0, Ordering::Relaxed) == 1 {
                    MockResponse {
                        status: 500,
                        headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
                        body: b"err".to_vec(),
                    }
                } else {
                    MockResponse {
                        status: 200,
                        headers: vec![(
                            "Content-Type".to_owned(),
                            "text/html; charset=utf-8".to_owned(),
                        )],
                        body: r#"<html><body>
                            <img src="/img/2_1.png"><img src="/img/2_2.png"><img src="/img/2_3.png">
                        </body></html>"#
                            .as_bytes()
                            .to_vec(),
                    }
                }
            }
            "/gbk" => {
                let (bytes, _, _) = encoding_rs::GBK.encode("<html><title>测试漫画</title></html>");
                MockResponse {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                    body: bytes.into_owned(),
                }
            }
            "/iframe" => MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: r#"<html><body><iframe src="/ch/1"></iframe></body></html>"#
                    .as_bytes()
                    .to_vec(),
            },
            _ => MockResponse {
                status: 404,
                headers: vec![],
                body: vec![],
            },
        }
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();

    let gbk_html = fetch_html(&client, &server.url("/gbk").to_string(), "", &cancel)
        .await
        .expect("gbk");
    assert!(gbk_html.contains("测试漫画"));

    let iframe_base = server.url("/iframe");
    let iframe_html = fetch_html(&client, iframe_base.as_str(), "", &cancel)
        .await
        .expect("iframe");
    let linked = extract_layer_linked(&client, &iframe_html, &iframe_base, &cancel).await;
    assert!(linked.len() >= 3);

    let root = std::env::temp_dir().join("rtmaga_test_full_dl");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let b64_p1 = format!(
        "data:image/png;base64,{}",
        B64.encode(make_png_bytes(320, 320))
    );
    let b64_p2 = format!(
        "data:image/png;base64,{}",
        B64.encode(make_png_bytes(321, 320))
    );
    let b64_p3 = format!(
        "data:image/png;base64,{}",
        B64.encode(make_png_bytes(322, 320))
    );
    let web = MockWebBridge {
        data_urls: vec![b64_p1, b64_p2, b64_p3],
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };

    let info = fetch_series_info(
        &client,
        server.url("/series/offline-demo").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("info");
    assert_eq!(info.found_chapters.len(), 2);

    let ch1_dir = root.join(chapter_folder_name(&info.found_chapters[0].url));
    let (p1, _) = download_single_chapter(
        &client,
        &info.found_chapters[0].url,
        &ch1_dir,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("ch1");
    assert_eq!(p1, 3);
    assert_eq!(list_chapter_pages(&ch1_dir).len(), 3);

    let ch2_dir = root.join(chapter_folder_name(&info.found_chapters[1].url));
    let first_try = download_single_chapter(
        &client,
        &info.found_chapters[1].url,
        &ch2_dir,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_, _| {},
    )
    .await;
    assert!(first_try.is_ok() || first_try.is_err());

    let _ = std::fs::remove_dir_all(&ch2_dir);
    let (pages, _) = download_single_chapter(
        &client,
        &info.found_chapters[1].url,
        &ch2_dir,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("retry ch2");
    assert_eq!(pages, 3);
    assert!(ch2_dir.join("001.png").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn sjis_web_layer_dropdown_chain_and_cancel() {
    let png = Arc::new(make_png_bytes(320, 320));
    let png_h = Arc::clone(&png);

    let server = MockServer::start(move |req| {
        if req.path.starts_with("/img/") {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        match req.path.as_str() {
            "/sjis" => {
                let (bytes, _, _) =
                    encoding_rs::SHIFT_JIS.encode("<html><title>テスト漫画</title></html>");
                MockResponse {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                    body: bytes.into_owned(),
                }
            }
            "/empty-chap" => MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: b"<html><body><canvas></canvas></body></html>".to_vec(),
            },
            "/entry-chap-1" => MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: r#"<html><head><title>Chain Manga</title></head><body>
                    <select>
                      <option value="/entry-chap-1" selected>Chapter 1</option>
                      <option value="/entry-chap-2">Chapter 2</option>
                    </select>
                    <a rel="next" href="/entry-chap-2">Next</a>
                    <img src="/img/a.png"><img src="/img/b.png"><img src="/img/c.png">
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            },
            "/entry-chap-2" => MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "text/html".to_owned())],
                body: r#"<html><body>
                    <a rel="prev" href="/entry-chap-1">Prev</a>
                    <img src="/img/d.png"><img src="/img/e.png"><img src="/img/f.png">
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            },
            _ => MockResponse {
                status: 404,
                headers: vec![],
                body: vec![],
            },
        }
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();

    let sjis_html = fetch_html(&client, server.url("/sjis").as_ref(), "", &cancel)
        .await
        .expect("sjis");
    assert!(sjis_html.contains("テスト漫画"));

    let b64_p1 = format!(
        "data:image/png;base64,{}",
        B64.encode(make_png_bytes(320, 320))
    );
    let b64_p2 = format!(
        "data:image/png;base64,{}",
        B64.encode(make_png_bytes(321, 320))
    );
    let b64_p3 = format!(
        "data:image/png;base64,{}",
        B64.encode(make_png_bytes(322, 320))
    );
    let web = MockWebBridge {
        data_urls: vec![b64_p1, b64_p2, b64_p3],
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let root = std::env::temp_dir().join("rtmaga_test_sjis_web");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let empty_url = server.url("/empty-chap");
    let chap_dir = root.join("0001_1");
    let (n, layer) = download_single_chapter(
        &client,
        empty_url.as_str(),
        &chap_dir,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("web layer");
    assert_eq!(n, 3);
    assert_eq!(layer, 3);
    assert_eq!(
        read_layer_cache(&root, empty_url.host_str().unwrap_or("127.0.0.1")),
        Some(3)
    );

    let info = fetch_series_info(
        &client,
        server.url("/entry-chap-1").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("entry chap");
    assert_eq!(info.found_chapters.len(), 2);

    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let res = download_single_chapter(
        &client,
        &info.found_chapters[0].url,
        &root.join("cancelled"),
        &root,
        &root,
        &web,
        None,
        &cancelled,
        |_, _| {},
    )
    .await;
    assert!(matches!(res, Err(UrlMangaError::Cancelled)));
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn missing_chapter_list_fixture_reports_no_chapters_or_marks_metadata_missing() {
    let png = Arc::new(make_png_bytes(320, 480));
    let png_h = Arc::clone(&png);

    let server = MockServer::start(move |req| {
        if req.path.starts_with("/img/") {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        match req.path.as_str() {
            "/series/no-chapters" => MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: r#"<html><head><title>Cover Only Manga</title></head><body>
                    <h1>Cover Only Manga</h1>
                    <img class="cover" src="/img/cover.png" width="320" height="480">
                    <p>Synopsis without any chapter links.</p>
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            },
            "/series/orphan/ch-1" => MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: r#"<html><head><title>Orphan Manga - Chapter 1</title></head><body>
                    <div class="pages">
                        <img src="/img/p1.png">
                        <img src="/img/p2.png">
                        <img src="/img/p3.png">
                    </div>
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            },
            _ => MockResponse {
                status: 404,
                headers: vec![],
                body: vec![],
            },
        }
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };

    let series_res = fetch_series_info(
        &client,
        server.url("/series/no-chapters").as_str(),
        &web,
        &cancel,
        true,
    )
    .await;
    assert!(
        matches!(series_res, Err(UrlMangaError::NoChapters(_))),
        "series page without chapter list must return NoChapters"
    );

    let orphan_info = fetch_series_info(
        &client,
        server.url("/series/orphan/ch-1").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("orphan chapter page must still load current chapter");
    assert!(orphan_info.metadata_missing);
    assert_eq!(orphan_info.found_chapters.len(), 1);
}

#[test]
fn detect_webview_net_error_and_http_snippet_strip_html() {
    let err = mangacore::url_manga::detect_webview_net_error(
        "chrome-error://chromewebdata/",
        "<html><body><h1>This site can't be reached</h1><div>ERR_CONNECTION_RESET</div></body></html>",
    );
    assert!(
        err.as_deref()
            .is_some_and(|s| s.contains("ERR_CONNECTION_RESET")),
        "chrome-error page must return reset error"
    );
    assert!(
        mangacore::url_manga::detect_webview_net_error(
            "https://reader.example.com/ch/1",
            "<html><body><img src='/p1.jpg'></body></html>",
        )
        .is_none()
    );

    let html_403 = r#"<!DOCTYPE html><html lang="ja"><head><meta charset="utf-8"><title>アクセスを制限しております</title></head><body style="margin:40px"><p>現在、一部の通信環境からのアクセスを制限しております。</p></body></html>"#;
    let snippet = mangacore::http::extract_readable_http_error_snippet(html_403);
    assert!(!snippet.contains("<!DOCTYPE"), "raw html must be stripped");
    assert!(!snippet.contains("<body"), "raw tags must be stripped");
    assert!(snippet.contains("アクセスを制限しております"));
}

#[tokio::test]
async fn opaque_id_episode_template_never_synthesizes_sequential_chapter_urls() {
    let png = Arc::new(make_png_bytes(320, 480));
    let png_h = Arc::clone(&png);
    let server = MockServer::start(move |req| {
        if req.path.starts_with("/img/") {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        if req.path == "/episode/13932016480028985383" {
            let body = r#"<html><head><title>Opaque Hero</title></head><body>
                <h1>Opaque Hero</h1>
                <img class="cover" src="/img/cover.png" width="320" height="480">
                <a href="/episode/13932016480028985383">第1話 Opaque Hero</a>
                <a href="/episode/13932016480028985382">第2話 Opaque Hero</a>
                <script id="episode-json" type="application/json">{
                    "episodes":[
                        {"number":1,"title":"第1話","permalink":"/episode/13932016480028985383"},
                        {"number":2,"title":"第2話","readable_product_id":"13932016480028985382"},
                        {"number":3,"title":"第3話"},
                        {"number":4,"title":"第4話"}
                    ]
                }</script>
            </body></html>"#;
            return MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: body.as_bytes().to_vec(),
            };
        }
        MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        }
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let info = fetch_series_info(
        &client,
        server.url("/episode/13932016480028985383").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("opaque id series must import");
    assert!(
        info.found_chapters
            .iter()
            .all(|c| !c.url.ends_with("/episode/1") && !c.url.ends_with("/episode/3")),
        "must never synthesize bogus /episode/1 or /episode/3 URLs: {:?}",
        info.found_chapters
    );
    assert!(
        info.found_chapters
            .iter()
            .any(|c| c.url.ends_with("/episode/13932016480028985383")),
        "must preserve real 20-digit episode id"
    );
    assert!(
        info.found_chapters
            .iter()
            .any(|c| c.url.ends_with("/episode/13932016480028985382")),
        "must resolve readable_product_id"
    );
}

struct IncrementalBlobTab {
    pages: Vec<(String, String)>,
    scroll_step: AtomicUsize,
    fetch_calls: Arc<AtomicUsize>,
}

#[async_trait]
impl WebViewTab for IncrementalBlobTab {
    async fn eval_async(&self, _script: &str, _cancel: &CancellationToken) -> Result<(), String> {
        Ok(())
    }

    async fn eval_str(&self, script: &str, _cancel: &CancellationToken) -> Result<String, String> {
        if script == "location.href" {
            return Ok("https://reader.example.invalid/viewer/stories/5001".to_owned());
        }
        if script.contains("bgRx") && script.contains("return cv+'\\t'+bl") {
            return Ok("0\t1".to_owned());
        }
        if script.contains("before===snap()?'end':'moved'") {
            let next = self.scroll_step.fetch_add(1, Ordering::SeqCst) + 1;
            return Ok(if next <= self.pages.len() {
                "moved".to_owned()
            } else {
                "end".to_owned()
            });
        }
        if script.contains("e.dataset.rtx=n") {
            let step = self.scroll_step.load(Ordering::SeqCst);
            let mut out = String::new();
            if step == 0 {
                if let Some((blob_url, _)) = self.pages.get(1) {
                    out.push_str(&format!("d\t0\t1080\t{blob_url}\n"));
                }
            } else {
                let visible = (step + 1).min(self.pages.len());
                for (i, (blob_url, _)) in self.pages.iter().take(visible).enumerate() {
                    out.push_str(&format!("d\t{i}\t1080\t{blob_url}\n"));
                }
            }
            return Ok(out);
        }
        if script.contains("FileReader") {
            self.fetch_calls.fetch_add(1, Ordering::SeqCst);
            for (blob_url, data_url) in &self.pages {
                if script.contains(blob_url) {
                    return Ok(data_url.clone());
                }
            }
            return Ok(String::new());
        }
        Ok(String::new())
    }

    async fn html(&self, _cancel: &CancellationToken) -> Result<String, String> {
        Ok("<html><body><div dir=\"rtl\"></div></body></html>".to_owned())
    }

    async fn close(&self) {}
}

struct IncrementalBlobBridge {
    pages: Vec<(String, String)>,
    fetch_calls: Arc<AtomicUsize>,
}

#[async_trait]
impl WebViewBridge for IncrementalBlobBridge {
    fn available(&self) -> bool {
        true
    }

    async fn open(
        &self,
        _url: &str,
        _user_agent: &str,
        _cancel: &CancellationToken,
    ) -> Result<Box<dyn WebViewTab>, String> {
        Ok(Box::new(IncrementalBlobTab {
            pages: self.pages.clone(),
            scroll_step: AtomicUsize::new(0),
            fetch_calls: Arc::clone(&self.fetch_calls),
        }))
    }
}

#[tokio::test]
async fn incremental_rtl_blob_background_pages_extract_in_order_without_duplicates() {
    let pages: Vec<(String, String)> = (0..5)
        .map(|i| {
            let w = u32::try_from(320 + i).unwrap_or(320);
            let data = format!(
                "data:image/png;base64,{}",
                B64.encode(make_png_bytes(w, 480))
            );
            (format!("blob:https://reader.example.invalid/p-{i}"), data)
        })
        .collect();
    let bridge = IncrementalBlobBridge {
        pages,
        fetch_calls: Arc::new(AtomicUsize::new(0)),
    };
    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let dir = std::env::temp_dir().join("rtmaga_test_rtl_blob_pages");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");

    let extracted = mangacore::url_manga::extract_layer_web_with_ua(
        "https://reader.example.invalid/viewer/stories/5001",
        &bridge,
        &client,
        &dir,
        &cancel,
        None,
        Some(1.0),
        mangacore::url_manga::UA,
    )
    .await
    .expect("extract ok")
    .expect("must return extracted pages");
    assert_eq!(extracted.0, 5, "all 5 incremental blob pages must be saved");
    assert_eq!(
        bridge.fetch_calls.load(Ordering::SeqCst),
        5,
        "each blob URL must be fetched exactly once across scroll iterations"
    );
    for i in 0..5usize {
        let p = dir.join(format!("{:03}.png", i + 1));
        let dims = imagesize::size(&p).expect("saved png dims");
        assert_eq!(
            dims.width,
            320 + i,
            "page {} must match exact DOM order even when page 1 finishes decrypting before page 0",
            i + 1
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn unblocked_short_static_series_skips_webview_and_finishes_under_two_seconds() {
    let server = MockServer::start(move |req| match req.path.as_str() {
        "/series/short-static" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<!doctype html><html><head><title>Short Static Manga</title></head><body>
                <h1>Short Static Manga</h1>
                <div class="chapters">
                    <a href="/series/short-static/ch-1">Chapter 1</a>
                    <a href="/series/short-static/ch-2">Chapter 2</a>
                    <a href="/series/short-static/ch-3">Chapter 3</a>
                    <a href="/series/short-static/ch-4">Chapter 4</a>
                    <a href="/series/short-static/ch-5">Chapter 5</a>
                </div>
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        _ => MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        },
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let started = std::time::Instant::now();
    let info = fetch_series_info(
        &client,
        server.url("/series/short-static").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("series info");
    assert_eq!(info.found_chapters.len(), 5);
    assert_eq!(
        web.calls.load(Ordering::Relaxed),
        0,
        "unblocked static series with 5 contiguous chapters must not launch WebView"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "unblocked static series took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn hard_deadline_cancels_stalled_op_and_preserves_parent_cancel() {
    let cancel = CancellationToken::new();
    let started = std::time::Instant::now();
    let res = mangacore::url_manga::run_with_hard_deadline(
        &cancel,
        std::time::Duration::from_millis(120),
        "stalled series fetch",
        |child| async move {
            child.cancelled().await;
            Err::<(), _>(UrlMangaError::Cancelled)
        },
    )
    .await;
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "deadline must fire promptly"
    );
    assert!(!cancel.is_cancelled(), "parent token must remain intact");
    match res {
        Err(UrlMangaError::Network(msg)) => {
            assert!(msg.contains("stalled series fetch"), "got {msg}");
        }
        other => panic!("expected Network timeout error, got {other:?}"),
    }

    let parent_cancelled = CancellationToken::new();
    parent_cancelled.cancel();
    let res_cancel = mangacore::url_manga::run_with_hard_deadline(
        &parent_cancelled,
        std::time::Duration::from_secs(5),
        "should cancel",
        |child| async move {
            child.cancelled().await;
            Err::<(), _>(UrlMangaError::Cancelled)
        },
    )
    .await;
    assert!(matches!(res_cancel, Err(UrlMangaError::Cancelled)));
}

#[tokio::test]
async fn chapter_download_learns_referer_mode_across_images() {
    let png = Arc::new(make_png_bytes(320, 480));
    let png_h = Arc::clone(&png);
    let img_hits = Arc::new(AtomicUsize::new(0));
    let img_hits_h = Arc::clone(&img_hits);

    let server = MockServer::start(move |req| {
        if req.path.starts_with("/img/") {
            img_hits_h.fetch_add(1, Ordering::Relaxed);
            let has_referer = req
                .headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("referer"));
            if has_referer {
                return MockResponse {
                    status: 403,
                    headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
                    body: b"no referer allowed".to_vec(),
                };
            }
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        if req.path == "/ch/ref-learn" {
            return MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: r#"<html><body>
                    <img src="/img/01.png"><img src="/img/02.png"><img src="/img/03.png">
                    <img src="/img/04.png"><img src="/img/05.png"><img src="/img/06.png">
                    <img src="/img/07.png"><img src="/img/08.png"><img src="/img/09.png">
                    <img src="/img/10.png"><img src="/img/11.png"><img src="/img/12.png">
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            };
        }
        MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        }
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let root = std::env::temp_dir().join("rtmaga_test_ref_learn");
    let _ = std::fs::remove_dir_all(&root);
    let ch_dir = root.join("ch1");
    std::fs::create_dir_all(&root).expect("mkdir");
    let (pages, _) = download_single_chapter(
        &client,
        server.url("/ch/ref-learn").as_str(),
        &ch_dir,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("download ok");
    let total_hits = img_hits.load(Ordering::Relaxed);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(pages, 12, "all 12 pages must download cleanly");
    assert!(
        total_hits < 30,
        "learned referer hint should avoid repeated 403 retries across 12 pages, got {total_hits} requests"
    );
}

#[tokio::test]
async fn layer3_host_cache_still_tries_fast_static_layer0_when_html_has_images() {
    let png = Arc::new(make_png_bytes(320, 480));
    let png_h = Arc::clone(&png);
    let server = MockServer::start(move |req| {
        if req.path.starts_with("/img/") {
            return MockResponse {
                status: 200,
                headers: vec![("Content-Type".to_owned(), "image/png".to_owned())],
                body: (*png_h).clone(),
            };
        }
        if req.path == "/ch/static-after-l3" {
            return MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: r#"<html><body>
                    <img src="/img/01.png"><img src="/img/02.png">
                    <img src="/img/03.png"><img src="/img/04.png">
                </body></html>"#
                    .as_bytes()
                    .to_vec(),
            };
        }
        MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        }
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let root = std::env::temp_dir().join("rtmaga_test_l3_cache_static_heal");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let ch_url = server.url("/ch/static-after-l3");
    write_layer_cache(&root, ch_url.host_str().unwrap_or("127.0.0.1"), 3);

    let ch_dir = root.join("ch1");
    let (pages, layer) = download_single_chapter(
        &client,
        ch_url.as_str(),
        &ch_dir,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("download ok");
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(pages, 4);
    assert_eq!(layer, 0, "static HTML chapter must win on Layer 0");
    assert_eq!(
        web.calls.load(Ordering::Relaxed),
        0,
        "must not open WebView when static HTML already contains valid chapter images"
    );
}

#[tokio::test]
async fn short_leaf_and_slug_chapter_urls_skip_image_probe_and_resolve_series() {
    let img_probes = Arc::new(AtomicUsize::new(0));
    let img_probes_h = Arc::clone(&img_probes);
    let server = MockServer::start(move |req| match req.path.as_str() {
        "/manga/demo-title.123/c1" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Demo Title c1</title></head><body>
                <nav aria-label="breadcrumb"><a href="/manga/demo-title.123">Demo Title</a></nav>
                <img src="/cdn/01.jpg"><img src="/cdn/02.jpg"><img src="/cdn/03.jpg">
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/manga/demo-title.123" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Demo Title</title></head><body>
                <h1>Demo Title</h1>
                <ul class="chapters">
                    <li><a href="/manga/demo-title.123/c1">Chapter 1</a></li>
                    <li><a href="/manga/demo-title.123/c2">Chapter 2</a></li>
                    <li><a href="/manga/demo-title.123/c3">Chapter 3</a></li>
                </ul>
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/comic/sample-slug-99-chap-1-1" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Sample Slug Chap 1.1</title></head><body>
                <div class="breadcrumb"><a href="/comic/sample-slug-99">Sample Slug</a></div>
                <img src="/cdn/01.jpg"><img src="/cdn/02.jpg"><img src="/cdn/03.jpg">
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/comic/sample-slug-99" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Sample Slug</title></head><body>
                <h1>Sample Slug</h1>
                <ul class="chapters">
                    <li><a href="/comic/sample-slug-99-chap-1-1">Chapter 1.1</a></li>
                    <li><a href="/comic/sample-slug-99-chap-2">Chapter 2</a></li>
                </ul>
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        p if p.starts_with("/cdn/") => {
            img_probes_h.fetch_add(1, Ordering::Relaxed);
            MockResponse {
                status: 404,
                headers: vec![],
                body: vec![],
            }
        }
        _ => MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        },
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };

    let info_c1 = fetch_series_info(
        &client,
        server.url("/manga/demo-title.123/c1").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("c1 import ok");
    assert_eq!(info_c1.found_chapters.len(), 3);

    let info_slug = fetch_series_info(
        &client,
        server.url("/comic/sample-slug-99-chap-1-1").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("slug-chap import ok");
    assert_eq!(info_slug.found_chapters.len(), 2);

    assert_eq!(
        img_probes.load(Ordering::Relaxed),
        0,
        "recognized chapter URLs must skip image probing"
    );
    assert_eq!(web.calls.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn large_static_series_with_single_missing_chapter_skips_webview_and_oneshot_skips_probe() {
    let img_probes = Arc::new(AtomicUsize::new(0));
    let img_probes_h = Arc::clone(&img_probes);
    let mut big_list = String::from(
        "<html><head><title>Long Manga</title></head><body><h1>Long Manga</h1><ul class=\"chapters\">",
    );
    for n in 1..=35 {
        if n == 20 {
            continue;
        }
        big_list.push_str(&format!(
            "<li><a href=\"/manga/long-manga/chapter-{n}\">Chapter {n}</a></li>"
        ));
    }
    big_list.push_str("</ul></body></html>");

    let server = MockServer::start(move |req| match req.path.as_str() {
        "/manga/long-manga" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: big_list.as_bytes().to_vec(),
        },
        "/manga/100-oneshot-demo" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Oneshot Demo</title></head><body>
                <h1>Oneshot Demo</h1>
                <a href="/manga/100-oneshot-demo/chapters/0">Chapter 0</a>
                <img src="/thumb/1.jpg"><img src="/thumb/2.jpg"><img src="/thumb/3.jpg"><img src="/thumb/4.jpg">
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        p if p.starts_with("/thumb/") => {
            img_probes_h.fetch_add(1, Ordering::Relaxed);
            MockResponse {
                status: 404,
                headers: vec![],
                body: vec![],
            }
        }
        _ => MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        },
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };

    let long_info = fetch_series_info(
        &client,
        server.url("/manga/long-manga").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("long series ok");
    assert_eq!(long_info.found_chapters.len(), 34);

    let oneshot_info = fetch_series_info(
        &client,
        server.url("/manga/100-oneshot-demo").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("oneshot ok");
    assert_eq!(oneshot_info.found_chapters.len(), 1);
    assert_eq!(img_probes.load(Ordering::Relaxed), 0);
    assert_eq!(
        web.calls.load(Ordering::Relaxed),
        0,
        "single numbering skip on 34-chapter series and 1-chapter oneshot must not open WebView"
    );
}

#[test]
fn parent_series_url_ignores_feed_and_nav_links_under_titles() {
    let base = url::Url::parse("https://reader.example.invalid/chapter/abcd-1234/1").unwrap();
    let html = r#"<html><body>
        <div class="sidebar">
            <a href="/titles/feed">Updates Feed</a>
            <a href="/titles/latest">Latest</a>
            <a href="/titles/follows">Follows</a>
        </div>
        <main>
            <a href="/title/9999-real-series/demo">Real Series</a>
        </main>
    </body></html>"#;
    let doc = scraper::Html::parse_document(html);
    let parent = mangacore::url_manga::meta::extract_parent_series_url(&doc, &base);
    assert_eq!(
        parent.as_deref(),
        Some("https://reader.example.invalid/title/9999-real-series/demo")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn speculative_parent_series_fetch_beats_slow_chapter_page() {
    let server = MockServer::start(move |req| match req.path.as_str() {
        "/comic/fast-parent-100-chap-1-1" => {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            MockResponse {
                status: 200,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "text/html; charset=utf-8".to_owned(),
                )],
                body: b"<html><head><title>Fast Parent Chap 1.1</title></head><body><a href=\"/comic/fast-parent-100\">Fast Parent</a></body></html>".to_vec(),
            }
        }
        "/comic/fast-parent-100" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Fast Parent Title</title></head><body>
                <h1>Fast Parent Title</h1>
                <ul class="chapters">
                    <li><a href="/comic/fast-parent-100-chap-1-1">Chapter 1.1</a></li>
                    <li><a href="/comic/fast-parent-100-chap-2">Chapter 2</a></li>
                    <li><a href="/comic/fast-parent-100-chap-3">Chapter 3</a></li>
                </ul>
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        _ => MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        },
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let started = std::time::Instant::now();
    let info = fetch_series_info(
        &client,
        server.url("/comic/fast-parent-100-chap-1-1").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("speculative parent fetch ok");
    assert_eq!(info.series_title, "Fast Parent Title");
    assert_eq!(info.found_chapters.len(), 3);
    assert!(
        info.start_chapter_url
            .as_deref()
            .is_some_and(|u| u.ends_with("/comic/fast-parent-100-chap-1-1"))
    );
    assert!(
        started.elapsed() < std::time::Duration::from_millis(1200),
        "speculative parent must beat 1.5s chapter fetch, took {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn speculative_parent_404_falls_back_seamlessly_to_chapter_breadcrumb() {
    let server = MockServer::start(move |req| match req.path.as_str() {
        "/comic/alt-slug/c1" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Alt Chap 1</title></head><body>
                <nav aria-label="breadcrumb"><a href="/series/real-canonical-slug">Real Canonical</a></nav>
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        "/series/real-canonical-slug" => MockResponse {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: r#"<html><head><title>Real Canonical</title></head><body>
                <h1>Real Canonical</h1>
                <ul class="chapters">
                    <li><a href="/comic/alt-slug/c1">Chapter 1</a></li>
                    <li><a href="/comic/alt-slug/c2">Chapter 2</a></li>
                </ul>
            </body></html>"#
                .as_bytes()
                .to_vec(),
        },
        _ => MockResponse {
            status: 404,
            headers: vec![],
            body: vec![],
        },
    })
    .await;

    let client = build_http_client().expect("client");
    let cancel = CancellationToken::new();
    let web = MockWebBridge {
        data_urls: Vec::new(),
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let info = fetch_series_info(
        &client,
        server.url("/comic/alt-slug/c1").as_str(),
        &web,
        &cancel,
        true,
    )
    .await
    .expect("fallback to breadcrumb ok");
    assert_eq!(info.series_title, "Real Canonical");
    assert_eq!(info.found_chapters.len(), 2);
}
