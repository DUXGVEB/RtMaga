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
    TrangThaiChuong, doc_manifest, tai_full_truyen, tai_mot_chuong, tao_manifest,
};
use mangacore::url_manga::meta::{
    danh_sach_chuong, lay_thong_tin_truyen, ten_truyen, trich_tag, url_truyen,
};
use mangacore::url_manga::{
    UrlMangaError, WebViewBridge, WebViewTab, chon, doc_cache, ghi_cache, ghi_loi, kiem_tra_chan,
    lop_html, lop_lienket, lop_raw, rac, tai_html, tao_client,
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
                out.push_str(&format!("d\t{i}\t\n"));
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
fn html_raw_rac_chon_and_metadata_fixtures() {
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

    let g0 = chon(lop_html(html, &base), None, false);
    assert!(!g0.is_empty());
    assert_eq!(g0[0].len(), 3);
    assert!(!rac("https://cdn.invalid/p/001.jpg", false));
    assert!(rac("https://ads.invalid/banner/logo.png", false));

    let doc = Html::parse_document(html);
    let title = ten_truyen(&doc, &base);
    assert!(!title.is_empty());
    let tags = trich_tag(&doc, &title, "manga.invalid");
    assert!(tags.iter().any(|t| t.eq_ignore_ascii_case("Action")));
    assert!(tags.iter().any(|t| t.eq_ignore_ascii_case("Adventure")));
    assert!(tags.iter().any(|t| t.eq_ignore_ascii_case("Comedy")));
    assert_eq!(
        url_truyen(&doc, &base).as_deref(),
        Some("https://manga.invalid/series/demo")
    );
    let series_base = Url::parse("https://manga.invalid/series/demo").expect("url");
    let chaps = danh_sach_chuong(&doc, &series_base);
    assert_eq!(chaps.len(), 3);

    let raw_html = r#"<script>window.__PAGES__ = ["https://cdn.invalid/r/1.webp","https://cdn.invalid/r/2.webp","https://cdn.invalid/r/3.webp"];</script>"#;
    let g1 = chon(lop_raw(raw_html, &base), None, false);
    assert_eq!(g1[0].len(), 3);
}

#[test]
fn cache_log_and_access_gate_detection() {
    let dir = std::env::temp_dir().join("rtmaga_test_cache_log");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    ghi_cache(&dir, "manga.invalid", 2);
    assert_eq!(doc_cache(&dir, "manga.invalid"), Some(2));
    ghi_loi(&dir, "https://manga.invalid/ch-1", "test_err");
    let log = std::fs::read_to_string(dir.join("loi.log")).expect("log");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(log.contains("https://manga.invalid/ch-1"));

    let login_url = Url::parse("https://manga.invalid/login").expect("url");
    assert!(matches!(
        kiem_tra_chan(
            "<html><body><input type='password'></body></html>",
            &login_url
        ),
        Some(UrlMangaError::LoginRequired(_))
    ));
    let pay_url = Url::parse("https://manga.invalid/vip").expect("url");
    assert!(matches!(
        kiem_tra_chan(
            "<html><body><div class=\"paywall\">Unlock with coins</div></body></html>",
            &pay_url
        ),
        Some(UrlMangaError::PaidContent(_))
    ));
}

#[tokio::test]
async fn full_manga_offline_download_resume_cancel_and_retry() {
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
            "/series" => MockResponse {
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
                let (bytes, _, _) = encoding_rs::GBK.encode("<html><title>æµ‹è¯•æ¼«ç”»</title></html>");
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

    let client = tao_client().expect("client");
    let cancel = CancellationToken::new();

    let gbk_html = tai_html(&client, &server.url("/gbk").to_string(), "", &cancel)
        .await
        .expect("gbk");
    assert!(gbk_html.contains("æµ‹è¯•æ¼«ç”»"));

    let iframe_base = server.url("/iframe");
    let iframe_html = tai_html(&client, iframe_base.as_str(), "", &cancel)
        .await
        .expect("iframe");
    let linked = lop_lienket(&client, &iframe_html, &iframe_base, &cancel).await;
    assert!(linked.len() >= 3);

    let root = std::env::temp_dir().join("rtmaga_test_full_dl");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");
    let probe = root.join("probe");
    let b64_png = format!("data:image/png;base64,{}", B64.encode(&*png));
    let web = MockWebBridge {
        data_urls: vec![b64_png.clone(), b64_png.clone(), b64_png],
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };

    let info = lay_thong_tin_truyen(
        &client,
        server.url("/series").as_str(),
        &root,
        &probe,
        &web,
        &cancel,
        true,
    )
    .await
    .expect("info");
    assert_eq!(info.chuong.len(), 2);

    let manga_dir = root.join("demo");
    let mut manifest = tao_manifest(info.tieu_de, info.tags, info.url, None, info.chuong);

    tai_full_truyen(
        &client,
        &manga_dir,
        &mut manifest,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_| {},
    )
    .await
    .expect("full");

    let saved = doc_manifest(&manga_dir).expect("read").expect("manifest");
    assert_eq!(saved.chuong[0].trang_thai, TrangThaiChuong::Done);
    assert_eq!(saved.chuong[1].trang_thai, TrangThaiChuong::Failed);

    let ch2_dir = manga_dir.join(&saved.chuong[1].thu_muc);
    let (pages, _) = tai_mot_chuong(
        &client,
        &saved.chuong[1],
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
async fn sjis_lop_web_dropdown_chain_and_cancel_resume() {
    let png = Arc::new(make_png_bytes(320, 320));
    let png_h = Arc::clone(&png);
    let ch1_hits = Arc::new(AtomicUsize::new(0));
    let ch1_hits_h = Arc::clone(&ch1_hits);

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
                    encoding_rs::SHIFT_JIS.encode("<html><title>ãƒ†ã‚¹ãƒˆæ¼«ç”»</title></html>");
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
            "/entry-chap-1" => {
                ch1_hits_h.fetch_add(1, Ordering::Relaxed);
                MockResponse {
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
                }
            }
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

    let client = tao_client().expect("client");
    let cancel = CancellationToken::new();

    let sjis_html = tai_html(&client, server.url("/sjis").as_ref(), "", &cancel)
        .await
        .expect("sjis");
    assert!(sjis_html.contains("ãƒ†ã‚¹ãƒˆæ¼«ç”»"));

    let b64_png = format!("data:image/png;base64,{}", B64.encode(&*png));
    let web = MockWebBridge {
        data_urls: vec![b64_png.clone(), b64_png.clone(), b64_png],
        dom: String::new(),
        calls: AtomicUsize::new(0),
    };
    let root = std::env::temp_dir().join("rtmaga_test_sjis_web");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("mkdir");

    let empty_url = server.url("/empty-chap");
    let web_chap = mangacore::url_manga::download::ChuongManifest {
        so_chap: "1".to_owned(),
        tieu_de: None,
        url: empty_url.to_string(),
        thu_muc: "0001_1".to_owned(),
        trang_thai: TrangThaiChuong::Pending,
        so_anh: 0,
        loi: None,
    };
    let chap_dir = root.join("0001_1");
    let (n, lop) = tai_mot_chuong(
        &client,
        &web_chap,
        &chap_dir,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_, _| {},
    )
    .await
    .expect("lop_web");
    assert_eq!(n, 3);
    assert_eq!(lop, 3);
    assert_eq!(
        doc_cache(&root, empty_url.host_str().unwrap_or("127.0.0.1")),
        Some(3)
    );

    let probe = root.join("probe");
    let info = lay_thong_tin_truyen(
        &client,
        server.url("/entry-chap-1").as_str(),
        &root,
        &probe,
        &web,
        &cancel,
        true,
    )
    .await
    .expect("entry chap");
    assert_eq!(info.chuong.len(), 2);

    let mut manifest = tao_manifest(info.tieu_de, info.tags, info.url, None, info.chuong);
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let res = tai_full_truyen(
        &client,
        &root.join("m"),
        &mut manifest,
        &root,
        &root,
        &web,
        None,
        &cancelled,
        |_| {},
    )
    .await;
    assert!(matches!(res, Err(UrlMangaError::Cancelled)));

    manifest.chuong[0].trang_thai = TrangThaiChuong::Done;
    manifest.chuong[0].so_anh = 3;
    let hits_before = ch1_hits.load(Ordering::Relaxed);
    tai_full_truyen(
        &client,
        &root.join("m"),
        &mut manifest,
        &root,
        &root,
        &web,
        None,
        &cancel,
        |_| {},
    )
    .await
    .expect("resume");
    assert_eq!(ch1_hits.load(Ordering::Relaxed), hits_before);
    assert_eq!(manifest.chuong[1].trang_thai, TrangThaiChuong::Done);
    let _ = std::fs::remove_dir_all(&root);
}
