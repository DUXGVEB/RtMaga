use std::fmt::Write as _;

use mangacore::CancellationToken;
use mangacore::url_manga::build_http_client;
use mangacore::url_manga::discover::{
    CanvasStatus, DiscoverCandidateInput, ProbePolicy, UrlSuggestionItem,
    classify_chapter_html_canvas, filter_url_suggestions, is_valid_discovery_query,
    normalize_title_query, probe_series_candidate, score_title_match, should_fire_canonical_wave,
    sort_url_suggestions,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

fn build_series_html(title: &str, prefix: &str, count: usize) -> String {
    let mut links = String::new();
    for i in 1..=count {
        let _ = write!(
            links,
            "<li><a href=\"{prefix}/chapter-{i}\">Chapter {i}</a></li>"
        );
    }
    format!(
        "<!doctype html><html><head><title>{title}</title></head><body><h1>{title}</h1><ul>{links}</ul></body></html>"
    )
}

fn build_non_canvas_chapter_html() -> String {
    "<!doctype html><html><body><div class=\"reader\">\
     <img src=\"https://cdn.example.invalid/p1.jpg\" width=\"800\" height=\"1200\"/>\
     <img src=\"https://cdn.example.invalid/p2.jpg\" width=\"800\" height=\"1200\"/>\
     <img src=\"https://cdn.example.invalid/p3.jpg\" width=\"800\" height=\"1200\"/>\
     <img src=\"https://cdn.example.invalid/p4.jpg\" width=\"800\" height=\"1200\"/>\
     </div></body></html>"
        .to_owned()
}

fn build_canvas_chapter_html() -> String {
    "<!doctype html><html><body><div class=\"reader\">\
     <canvas id=\"c1\" width=\"800\" height=\"1200\"></canvas>\
     <script>const ctx = c1.getContext('2d'); ctx.drawImage(img, 0, 0);</script>\
     </div></body></html>"
        .to_owned()
}

async fn spawn_mock_discovery_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind local mock discovery server");
    let addr = listener.local_addr().expect("read local addr");
    let base = format!("http://{addr}");
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0_u8; 4096];
                let Ok(n) = sock.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let (status, body) = match path {
                    "/s1/manga/star-chronicles" => (
                        "200 OK",
                        build_series_html("Star Chronicles", "/s1/manga/star-chronicles", 180),
                    ),
                    "/s2/manga/star-chronicles" => (
                        "200 OK",
                        build_series_html("Star Chronicles", "/s2/manga/star-chronicles", 120),
                    ),
                    "/s3/manga/star-chronicles" => (
                        "200 OK",
                        build_series_html("Star Chronicles", "/s3/manga/star-chronicles", 120),
                    ),
                    "/s4/manga/star-chronicles" => {
                        ("401 Unauthorized", "Login required".to_owned())
                    }
                    "/s5/manga/unrelated-cooking" => (
                        "200 OK",
                        build_series_html("Cooking Diary", "/s5/manga/unrelated-cooking", 300),
                    ),
                    p if p.starts_with("/s1/manga/star-chronicles/chapter-")
                        || p.starts_with("/s3/manga/star-chronicles/chapter-") =>
                    {
                        ("200 OK", build_canvas_chapter_html())
                    }
                    p if p.starts_with("/s2/manga/star-chronicles/chapter-") => {
                        ("200 OK", build_non_canvas_chapter_html())
                    }
                    _ => ("404 Not Found", "not found".to_owned()),
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    (base, handle)
}

#[test]
fn title_normalization_and_fuzzy_matching_handle_partial_vn_and_cjk() {
    assert!(
        !is_valid_discovery_query("a"),
        "single ascii char should not trigger discovery"
    );
    assert!(
        is_valid_discovery_query("龍"),
        "single CJK char should be valid discovery query"
    );
    assert_eq!(
        normalize_title_query("Đấu Phá Thương Khung!"),
        "dau pha thuong khung",
        "vietnamese diacritics and d-stroke should normalize cleanly"
    );
    let partial = score_title_match("star chron", &[], "Star Chronicles");
    assert!(
        partial >= 0.75,
        "partial title must score high, got {partial}"
    );
    let alt_hit = score_title_match("one pie", &["ワンピース".to_owned()], "ワンピース");
    assert!(
        alt_hit >= 0.99,
        "canonical alt title match must score 1.0, got {alt_hit}"
    );
    let unrelated = score_title_match("star chron", &[], "Cooking Diary");
    assert!(
        unrelated < 0.42,
        "unrelated title must be below threshold, got {unrelated}"
    );
    assert!(
        should_fire_canonical_wave("one pie", "One Piece"),
        "partial query diverging from canonical title should trigger wave 2"
    );
    assert!(
        !should_fire_canonical_wave("One Piece", "One Piece"),
        "exact canonical match must not fire duplicate wave 2"
    );
}

#[test]
fn chapter_html_classifier_separates_non_canvas_and_canvas() {
    let chap_url = Url::parse("https://reader.example.invalid/ch-1").expect("valid url");
    assert_eq!(
        classify_chapter_html_canvas(&build_non_canvas_chapter_html(), &chap_url),
        CanvasStatus::NonCanvas,
        "chapter with >= 3 static images and no canvas must classify as NonCanvas"
    );
    assert_eq!(
        classify_chapter_html_canvas(&build_canvas_chapter_html(), &chap_url),
        CanvasStatus::CanvasLikely,
        "chapter with canvas + drawImage must classify as CanvasLikely"
    );
}

fn mock_candidate(url: String, title: &str, source_name: &str) -> DiscoverCandidateInput {
    DiscoverCandidateInput {
        url,
        title: title.to_owned(),
        source_name: source_name.to_owned(),
        cover_url: None,
        latest_chapter_label: None,
        host_canvas_hint: CanvasStatus::Unknown,
        already_in_library: false,
        library_manga_id: None,
    }
}

#[tokio::test]
async fn discovery_ranks_chapter_count_before_non_canvas_and_filters_blocked_and_unrelated() {
    let (base, server_handle) = spawn_mock_discovery_server().await;
    let client = build_http_client().expect("build reqwest client");
    let cancel = CancellationToken::new();

    let candidates = vec![
        mock_candidate(
            format!("{base}/s3/manga/star-chronicles"),
            "Star Chronicles",
            "Source 3",
        ),
        mock_candidate(
            format!("{base}/s2/manga/star-chronicles"),
            "Star Chronicles",
            "Source 2",
        ),
        mock_candidate(
            format!("{base}/s1/manga/star-chronicles"),
            "Star Chronicles",
            "Source 1",
        ),
        mock_candidate(
            format!("{base}/s4/manga/star-chronicles"),
            "Star Chronicles",
            "Source 4",
        ),
        mock_candidate(
            format!("{base}/s5/manga/unrelated-cooking"),
            "Cooking Diary",
            "Source 5",
        ),
    ];

    let mut probed: Vec<UrlSuggestionItem> = Vec::new();
    for cand in &candidates {
        if let Some(item) = probe_series_candidate(
            &client,
            cand,
            "star chron",
            &["Star Chronicles".to_owned()],
            ProbePolicy::AllowLocalTest,
            true,
            &cancel,
        )
        .await
        {
            probed.push(item);
        }
    }
    sort_url_suggestions(&mut probed);

    assert_eq!(
        probed.len(),
        3,
        "blocked 401 and unrelated sources must be filtered out"
    );
    assert_eq!(
        (probed[0].effective_chapters, probed[0].canvas_status),
        (180, CanvasStatus::CanvasLikely),
        "highest chapter count (180 ch) must rank first even if canvas"
    );
    assert_eq!(
        (probed[1].effective_chapters, probed[1].canvas_status),
        (120, CanvasStatus::NonCanvas),
        "on tied chapter count (120 ch), non-canvas must beat canvas"
    );
    assert_eq!(
        (probed[2].effective_chapters, probed[2].canvas_status),
        (120, CanvasStatus::CanvasLikely),
        "tied 120 ch canvas must rank below 120 ch non-canvas"
    );

    let only_direct = filter_url_suggestions(probed, true);
    assert_eq!(
        only_direct.len(),
        1,
        "non_canvas_only filter must keep only verified NonCanvas results"
    );
    assert_eq!(
        only_direct[0].source_name, "Source 2",
        "Source 2 should be the sole NonCanvas entry"
    );

    server_handle.abort();
}
