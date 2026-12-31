use mangacore::url_manga::meta::fetch_series_info;
use mangacore::url_manga::{NoopWebViewBridge, UrlMangaError, build_http_client};
use mangacore::{
    CancellationToken, HttpClient, ScrapeError, detect_site_structure, url_gate_manga,
    url_gate_source,
};

#[tokio::test]
async fn url_to_manga_adapter_rejects_single_media_and_posts_before_network() {
    let client = build_http_client().expect("build http client");
    let cancel = CancellationToken::new();
    let web = NoopWebViewBridge;

    for raw in [
        "https://example.invalid/user/status/1000000000000000001",
        "https://example.invalid/pin/100000000000000001/",
        "https://example.invalid/index.php?page=post&s=view&id=1000001",
        "https://example.invalid/originals/aa/sample.jpg",
        "https://example.invalid/media/sample?format=png",
        "https://example.invalid/posts/100001",
        "https://example.invalid/en/artworks/100001",
        "https://example.invalid/r/sample/comments/abc123/post",
    ] {
        let err = fetch_series_info(&client, raw, &web, &cancel, false)
            .await
            .expect_err("single image or post url must be blocked before network");
        match err {
            UrlMangaError::InvalidUrl(msg) => {
                assert_eq!(
                    msg,
                    url_gate_manga::BLOCKED_MESSAGE,
                    "unexpected message for {raw}"
                );
            }
            other => panic!("expected InvalidUrl for {raw}, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn url_to_source_adapter_rejects_single_media_and_posts_before_network() {
    let http = HttpClient::new().expect("build core http client");

    for raw in [
        "https://example.invalid/user/status/1000000000000000001",
        "example.invalid/pin/100000000000000001/",
        "<https://example.invalid/index.php?page=post&s=view&id=1000001>",
        "https://example.invalid/originals/aa/sample.webp",
        "https://example.invalid/media/sample?fm=jpg",
        "https://example.invalid/post/show/100001",
        "https://example.invalid/artist/art/work-100001",
    ] {
        let err = detect_site_structure(&http, raw)
            .await
            .expect_err("single image or post url must be blocked before network");
        match err {
            ScrapeError::InvalidUrl(msg) => {
                assert_eq!(
                    msg,
                    url_gate_source::BLOCKED_MESSAGE,
                    "unexpected message for {raw}"
                );
            }
            other => panic!("expected InvalidUrl for {raw}, got {other:?}"),
        }
    }
}

#[test]
fn manga_gate_stays_compatible_with_title_discovery_queries() {
    for query in [
        "One Piece",
        "Re.Sample",
        "Sample/Stay",
        "vol.2",
        "solo adventure",
        "truyen hanh dong",
        "sample status 1000000000000000001",
    ] {
        assert_eq!(
            url_gate_manga::gate(query),
            1,
            "manga gate must not block title query: {query}"
        );
    }
}
