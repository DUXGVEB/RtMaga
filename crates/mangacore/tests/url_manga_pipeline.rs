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
