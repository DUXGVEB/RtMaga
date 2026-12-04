//! Comprehensive offline synthetic unit tests for all 26 Japanese official manga platform
//! adapters, URL routing, chapter access state classification, age ratings, and descrambling
//! metadata extraction.
//!
//! Strictly uses purely synthetic IDs (`100001`, `900001`, `00000000000000000000000000000001`)
//! and generic titles (`"Synthetic Sample Series"`, `"Episode 1"`).

use url::Url;

use super::{
    JpPortalEngine, alphapolis, classify_jp_url, comic_walker, comici, gangan_online, ganma,
    gigaviewer, jp_portal_catalog, magapoke, mangaplus, mangaz, niconico, pixiv_comic,
    portal_by_id, urasunday,
};
use crate::diagnostics::SourceErrorCode;
use crate::model::{ChapterAccessState, DescrambleSpec};
use crate::recognize::UrlKind;
use crate::registry::Registry;

const ROUTE_CASES: &[(&str, &str, UrlKind)] = &[
    // 11 GigaViewer domains
    (
        "https://shonenjumpplus.com/episode/900001",
        "shonenjumpplus",
        UrlKind::ChapterPage,
    ),
    (
        "https://www.shonenjumpplus.com/series/100001",
        "shonenjumpplus",
        UrlKind::MangaDetail,
    ),
    (
        "https://tonarinoyj.jp/episode/900002",
        "tonarinoyj",
        UrlKind::ChapterPage,
    ),
    (
        "https://comic-days.com/series/100003",
        "comic_days",
        UrlKind::MangaDetail,
    ),
    (
        "https://www.sunday-webry.com/episode/900004",
        "sunday_webry",
        UrlKind::ChapterPage,
    ),
    (
        "https://sunday-webry.com/rss",
        "sunday_webry",
        UrlKind::CatalogPage,
    ),
    (
        "https://kuragebunch.com/episode/900005",
        "kuragebunch",
        UrlKind::ChapterPage,
    ),
    (
        "https://comic-zenon.com/series/100006",
        "comic_zenon",
        UrlKind::MangaDetail,
    ),
    (
        "https://comic-gardo.com/episode/900007",
        "comic_gardo",
        UrlKind::ChapterPage,
    ),
    (
        "https://comic-earthstar.com/series/100008",
        "comic_earthstar",
        UrlKind::MangaDetail,
    ),
    (
        "https://comic-action.com/episode/900009",
        "comic_action",
        UrlKind::ChapterPage,
    ),
    (
        "https://magcomi.com/rss/series/100010",
        "magcomi",
        UrlKind::MangaDetail,
    ),
    (
        "https://ichicomi.com/episode/900011",
        "ichicomi",
        UrlKind::ChapterPage,
    ),
    // 5 Comici+ domains
    (
        "https://championcross.jp/series/00000000000000000000000000000001",
        "championcross",
        UrlKind::MangaDetail,
    ),
    (
        "https://youngchampion.jp/episodes/00000000000000000000000000000002",
        "youngchampion",
        UrlKind::ChapterPage,
    ),
    (
        "https://younganimal.com/series/00000000000000000000000000000003",
        "younganimal",
        UrlKind::MangaDetail,
    ),
    (
        "https://takecomic.jp/episodes/00000000000000000000000000000004",
        "takecomic",
        UrlKind::ChapterPage,
    ),
    (
        "https://comic-growl.com/series/00000000000000000000000000000005",
        "comic_growl",
        UrlKind::MangaDetail,
    ),
    // 10 Standalone domains (including www/apex variants)
    (
        "https://comic.pixiv.net/works/100001",
        "pixiv_comic",
        UrlKind::MangaDetail,
    ),
    (
        "https://comic.pixiv.net/viewer/stories/900001",
        "pixiv_comic",
        UrlKind::ChapterPage,
    ),
    (
        "https://comic-walker.com/detail/SYN_000001",
        "comic_walker",
        UrlKind::MangaDetail,
    ),
    (
        "https://www.comic-walker.com/detail/SYN_000001/episodes/SYN_EP_0001",
        "comic_walker",
        UrlKind::ChapterPage,
    ),
    (
        "https://manga.nicovideo.jp/comic/100001",
        "niconico_manga",
        UrlKind::MangaDetail,
    ),
    (
        "https://seiga.nicovideo.jp/manga/100001",
        "niconico_manga",
        UrlKind::MangaDetail,
    ),
    (
        "https://manga.nicovideo.jp/watch/mg900001",
        "niconico_manga",
        UrlKind::ChapterPage,
    ),
    (
        "https://pocket.shonenmagazine.com/title/100001",
        "magapoke",
        UrlKind::MangaDetail,
    ),
    (
        "https://pocket.shonenmagazine.com/title/100001/episode/900001",
        "magapoke",
        UrlKind::ChapterPage,
    ),
    (
        "https://www.ganganonline.com/title/100001",
        "gangan_online",
        UrlKind::MangaDetail,
    ),
    (
        "https://ganganonline.com/title/100001/chapter/900001",
        "gangan_online",
        UrlKind::ChapterPage,
    ),
    (
        "https://urasunday.com/title/100001",
        "urasunday",
        UrlKind::MangaDetail,
    ),
    (
        "https://www.urasunday.com/title/100001/900001",
        "urasunday",
        UrlKind::ChapterPage,
    ),
    (
        "https://www.alphapolis.co.jp/manga/official/100001/200001",
        "alphapolis",
        UrlKind::MangaDetail,
    ),
    (
        "https://alphapolis.co.jp/manga/official/100001/200001/episode/900001",
        "alphapolis",
        UrlKind::ChapterPage,
    ),
    (
        "https://ganma.jp/web/magazine/synthetic_alias",
        "ganma",
        UrlKind::MangaDetail,
    ),
    (
        "https://www.ganma.jp/web/viewer/synthetic_alias/00000000-0000-0000-0000-000000000001",
        "ganma",
        UrlKind::ChapterPage,
    ),
    (
        "https://www.mangaz.com/series/detail/100001",
        "mangaz",
        UrlKind::MangaDetail,
    ),
    (
        "https://mangaz.com/virgo/view/900001",
        "mangaz",
        UrlKind::ChapterPage,
    ),
    (
        "https://mangaplus.shueisha.co.jp/titles/100001",
        "mangaplus",
        UrlKind::MangaDetail,
    ),
    (
        "https://mangaplus.shueisha.co.jp/viewer/900001",
        "mangaplus",
        UrlKind::ChapterPage,
    ),
];

#[test]
fn catalog_exposes_26_generic_root_domains_only() {
    let catalog = jp_portal_catalog();
    assert_eq!(
        catalog.len(),
        26,
        "catalog must contain exactly 26 official Japanese platforms"
    );

    let gv_count = catalog
        .iter()
        .filter(|p| p.engine == JpPortalEngine::GigaViewer)
        .count();
    let comici_count = catalog
        .iter()
        .filter(|p| p.engine == JpPortalEngine::Comici)
        .count();
    let standalone_count = catalog
        .iter()
        .filter(|p| p.engine == JpPortalEngine::Standalone)
        .count();
    assert_eq!(gv_count, 11, "GigaViewer must cover 11 portals");
    assert_eq!(comici_count, 5, "Comici+ must cover 5 portals");
    assert_eq!(standalone_count, 10, "Standalone must cover 10 portals");

    let registry = Registry::new().expect("Registry initializes offline");
    for portal in catalog {
        let base = Url::parse(portal.base_url).expect("portal base_url must be valid URL");
        assert!(
            base.path() == "/" || base.path() == "/manga/official",
            "portal {} base_url must be a generic root domain URL (got {})",
            portal.id,
            portal.base_url
        );
        assert!(
            base.query().is_none(),
            "portal {} base_url must not carry query strings",
            portal.id
        );
        assert_eq!(
            registry.matching_adapter_id(&base),
            Some(portal.id),
            "Registry must route portal {} base_url to its own adapter",
            portal.id
        );
    }
}

#[test]
fn registry_routes_all_26_jp_domains_and_scopes_shared_hosts() {
    let registry = Registry::new().expect("Registry initializes offline");
    for &(raw_url, expected_id, expected_kind) in ROUTE_CASES {
        let u = Url::parse(raw_url).expect("synthetic test URL parses");
        assert_eq!(
            registry.matching_adapter_id(&u),
            Some(expected_id),
            "Registry must route {raw_url} to adapter '{expected_id}'"
        );
        let classified = classify_jp_url(&u).expect("classify_jp_url must recognize URL");
        assert_eq!(
            classified.0, expected_id,
            "classify_jp_url adapter mismatch for {raw_url}"
        );
        assert_eq!(
            classified.2, expected_kind,
            "classify_jp_url UrlKind mismatch for {raw_url}"
        );
    }

    let seiga_illust = Url::parse("https://seiga.nicovideo.jp/seiga/im900001").expect("valid url");
    assert_eq!(
        registry.matching_adapter_id(&seiga_illust),
        None,
        "seiga.nicovideo.jp non-/manga/ URL must not match niconico_manga"
    );
    let alpha_novel =
        Url::parse("https://www.alphapolis.co.jp/novel/100001/200001").expect("valid url");
    assert_eq!(
        registry.matching_adapter_id(&alpha_novel),
        None,
        "alphapolis.co.jp /novel/ URL must not match alphapolis official manga"
    );
}

#[test]
fn gigaviewer_parses_episode_json_access_states_descramble_and_atom_rss() {
    let portal = portal_by_id("shonenjumpplus").expect("shonenjumpplus registered");
    let ep_url = Url::parse("https://shonenjumpplus.com/episode/900001").expect("valid url");

    let episode_html = r#"<!doctype html>
    <html><head><title>Episode 1 - Synthetic Sample Series</title></head>
    <body>
      <script id="episode-json" type="text/json" data-value="{&quot;readableProduct&quot;:{&quot;id&quot;:&quot;900001&quot;,&quot;title&quot;:&quot;第1話 合成テスト&quot;,&quot;number&quot;:1,&quot;isPublic&quot;:true,&quot;series&quot;:{&quot;id&quot;:&quot;100001&quot;,&quot;title&quot;:&quot;Synthetic Sample Series&quot;,&quot;author&quot;:&quot;Synthetic Author&quot;,&quot;thumbnailUri&quot;:&quot;https://cdn.example.invalid/thumb.jpg&quot;,&quot;ageRating&quot;:&quot;R15&quot;},&quot;prevReadableProductUri&quot;:null,&quot;nextReadableProductUri&quot;:&quot;https://shonenjumpplus.com/episode/900002&quot;,&quot;pageStructure&quot;:{&quot;choJuGiga&quot;:&quot;baku&quot;,&quot;divideNum&quot;:4,&quot;multiple&quot;:8,&quot;pages&quot;:[{&quot;type&quot;:&quot;main&quot;,&quot;src&quot;:&quot;https://cdn.example.invalid/p1.jpg&quot;},{&quot;type&quot;:&quot;backMatter&quot;,&quot;src&quot;:&quot;https://cdn.example.invalid/ad.jpg&quot;},{&quot;type&quot;:&quot;main&quot;,&quot;src&quot;:&quot;https://cdn.example.invalid/p2.jpg&quot;}]}}}"></script>
      <ul class="series-episode-list">
        <li class="episode series-episode-list-is-free" data-is-free="true"><a href="/episode/900001">第1話</a></li>
        <li class="episode wait-free" data-wait-free="true" data-wait-free-at="2026-12-02T00:00:00Z"><a href="/episode/900002">第2話</a></li>
        <li class="episode private" data-point="40"><a href="/episode/900003">第3話</a></li>
      </ul>
    </body></html>"#;

    let parsed = gigaviewer::parse_episode_html(episode_html, &ep_url, portal)
        .expect("GigaViewer episode HTML parses");
    assert_eq!(
        parsed.access_state,
        ChapterAccessState::Free,
        "episode 1 must be Free"
    );
    assert_eq!(
        parsed.chapter.images.len(),
        2,
        "only main pages should be kept"
    );
    assert_eq!(
        parsed.chapter.images[0].descramble,
        Some(DescrambleSpec::GigaViewerGrid {
            cols: 4,
            rows: 4,
            divide_num: 4,
            multiple: 8,
        }),
        "choJuGiga='baku' must attach 4x4 GigaViewerGrid descramble spec"
    );
    assert_eq!(
        parsed.manga.age_rating.as_deref(),
        Some("suggestive"),
        "R15 age rating must normalize to suggestive"
    );
    assert_eq!(
        parsed.manga.chapters.len(),
        3,
        "all 3 sibling episodes must be extracted"
    );
    assert_eq!(
        parsed.manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "ep2 WaitFree"
    );
    assert_eq!(
        parsed.manga.chapters[1].wait_free_at.as_deref(),
        Some("2026-12-02T00:00:00Z"),
        "ep2 wait_free_at must be preserved"
    );
    assert_eq!(
        parsed.manga.chapters[2].access_state,
        ChapterAccessState::Locked,
        "ep3 Locked"
    );

    let rss_url = Url::parse("https://shonenjumpplus.com/rss/series/100001").expect("valid url");
    let rss_xml = r#"<?xml version="1.0" encoding="utf-8"?>
    <feed xmlns="http://www.w3.org/2005/Atom">
      <title>Synthetic Sample Series</title>
      <author><name>Synthetic Author</name></author>
      <entry>
        <title>第2話</title>
        <link href="https://shonenjumpplus.com/episode/900002"/>
        <published>2026-12-01T00:00:00Z</published>
        <enclosure url="https://cdn.example.invalid/cover.jpg" type="image/jpeg"/>
      </entry>
      <entry>
        <title>第1話</title>
        <link href="https://shonenjumpplus.com/episode/900001"/>
        <published>2026-11-24T00:00:00Z</published>
      </entry>
    </feed>"#;
    let rss_manga = gigaviewer::parse_atom_series_rss(rss_xml, &rss_url, portal)
        .expect("Atom series RSS parses");
    assert_eq!(rss_manga.chapters.len(), 2, "RSS must parse both entries");
    assert_eq!(
        rss_manga.chapters[0].number,
        Some(1.0),
        "RSS chapters must be ordered oldest -> newest"
    );
    assert!(
        rss_manga.cover.is_some(),
        "RSS enclosure cover must be extracted"
    );
}

#[test]
fn comici_parses_series_viewer_bootstrap_tile_permutation_and_locked_error() {
    let portal = portal_by_id("championcross").expect("championcross registered");
    let series_url = Url::parse("https://championcross.jp/series/00000000000000000000000000000001")
        .expect("valid url");
    let series_html = r#"<!doctype html>
    <html><head><meta property="og:title" content="Synthetic Sample Series"></head>
    <body>
      <script id="series-json" type="application/json">{
        "title": "Synthetic Sample Series",
        "ageRating": "18+",
        "episodes": [
          {"id": "00000000000000000000000000000011", "title": "第1話", "isFree": true},
          {"id": "00000000000000000000000000000012", "title": "第2話", "isWaitFree": true, "waitFreeAt": "2026-12-03T12:00:00Z"},
          {"id": "00000000000000000000000000000013", "title": "第3話", "point": 60}
        ]
      }</script>
    </body></html>"#;

    let manga =
        comici::parse_series_html(series_html, &series_url, portal).expect("Comici+ series parses");
    assert_eq!(
        manga.age_rating.as_deref(),
        Some("18+"),
        "Comici+ age_rating parses"
    );
    assert_eq!(manga.chapters.len(), 3, "Comici+ extracts all 3 episodes");
    assert_eq!(
        manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "ep2 WaitFree"
    );
    assert_eq!(
        manga.chapters[2].access_state,
        ChapterAccessState::Locked,
        "ep3 Locked"
    );

    let ep_url = Url::parse("https://championcross.jp/episodes/00000000000000000000000000000011")
        .expect("valid url");
    let viewer_html = r#"<div id="comici-viewer" comici-viewer-id="00000000000000000000000000000011" comici-member-id="0" data-page-count="12"></div><a href="/series/00000000000000000000000000000001">Back</a>"#;
    let boot = comici::extract_viewer_bootstrap(viewer_html, &ep_url)
        .expect("Comici+ viewer bootstrap extracts");
    assert_eq!(
        boot.viewer_id, "00000000000000000000000000000011",
        "viewer ID matches"
    );
    assert_eq!(boot.page_count, Some(12), "page count matches");

    let contents_json = r#"{
        "code": 1000,
        "title": "第1話",
        "result": [
            {
                "imageUrl": "https://cdn.example.invalid/comici_p1.jpg",
                "scramble": "[15,14,13,12,11,10,9,8,7,6,5,4,3,2,1,0]"
            }
        ]
    }"#;
    let ch = comici::parse_viewer_contents_json(contents_json, &ep_url, portal)
        .expect("Comici+ contentsInfo parses");
    assert_eq!(ch.images.len(), 1, "1 page extracted");
    assert!(
        matches!(
            &ch.images[0].descramble,
            Some(DescrambleSpec::TilePermutation { cols: 4, rows: 4, order, .. }) if order.len() == 16 && order[0] == 15
        ),
        "Comici+ scramble string must map to 4x4 TilePermutation"
    );

    let locked_json = r#"{"code": 4020, "message": "ポイントが必要です", "result": []}"#;
    let err = comici::parse_viewer_contents_json(locked_json, &ep_url, portal)
        .expect_err("locked Comici+ episode must return paywall error");
    assert_eq!(
        err.error_code(),
        SourceErrorCode::PaywallOrSubscriptionRequired,
        "locked Comici+ episode must classify as PaywallOrSubscriptionRequired"
    );
}

#[test]
fn pixiv_and_kadocomi_parse_synthetic_fixtures() {
    let pixiv_work_url = Url::parse("https://comic.pixiv.net/works/100001").expect("valid url");
    let pixiv_work_json = r#"{
        "data": {
            "official_work": {
                "id": 100001,
                "name": "Synthetic Sample Series",
                "author": "Synthetic Author",
                "age_rating": "safe",
                "stories": [
                    {"readable": true, "story": {"id": 900001, "short_name": "第1話"}},
                    {"readable": false, "is_wait_free": true, "wait_free_at": "2026-12-04T00:00:00Z", "story": {"id": 900002, "short_name": "第2話"}}
                ]
            }
        }
    }"#;
    let pixiv_manga =
        pixiv_comic::parse_work_json(pixiv_work_json, &pixiv_work_url).expect("pixiv work parses");
    assert_eq!(pixiv_manga.chapters.len(), 2, "pixiv extracts 2 stories");
    assert_eq!(
        pixiv_manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "pixiv story 2 WaitFree"
    );

    let pixiv_story_url =
        Url::parse("https://comic.pixiv.net/viewer/stories/900001").expect("valid url");
    let pixiv_viewer_json = r#"{
        "data": {
            "reading_episode": {
                "title": "第1話",
                "readable": true,
                "pages": [{"url": "https://cdn.example.invalid/pixiv_1.jpg", "scramble_seed": 4242, "gridsize": 4}]
            }
        }
    }"#;
    let pixiv_ch = pixiv_comic::parse_story_viewer_json(pixiv_viewer_json, &pixiv_story_url)
        .expect("pixiv viewer parses");
    assert!(
        matches!(
            pixiv_ch.images[0].descramble,
            Some(DescrambleSpec::TilePermutation {
                cols: 4,
                rows: 4,
                ..
            })
        ),
        "pixiv seeded page must produce TilePermutation"
    );
    assert_eq!(
        pixiv_ch.images[0]
            .headers
            .get("X-Requested-With")
            .map(String::as_str),
        Some("pixivcomic"),
        "pixiv page must carry X-Requested-With header"
    );

    let kadocomi_url = Url::parse("https://comic-walker.com/detail/SYN_000001").expect("valid url");
    let kadocomi_html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"work":{"code":"SYN_000001","title":"Synthetic Sample Series","isAdult":true},"episodes":[{"id":"EP01","title":"第1話","serviceStatus":"free"},{"id":"EP02","title":"第2話","serviceStatus":"wait_free","waitFreeAt":"2026-12-05T00:00:00Z"},{"id":"EP03","title":"第3話","serviceStatus":"paid","point":50}]}}}</script>"#;
    let kadocomi_manga =
        comic_walker::parse_series_html(kadocomi_html, &kadocomi_url).expect("KadoComi parses");
    assert_eq!(
        kadocomi_manga.age_rating.as_deref(),
        Some("18+"),
        "KadoComi adult rating maps to 18+"
    );
    assert_eq!(
        kadocomi_manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "KadoComi ep2 WaitFree"
    );
    assert_eq!(
        kadocomi_manga.chapters[2].access_state,
        ChapterAccessState::Locked,
        "KadoComi ep3 Locked"
    );

    let kadocomi_ep_url =
        Url::parse("https://comic-walker.com/detail/SYN_000001/episodes/EP01").expect("valid url");
    let kadocomi_viewer = r#"{"episode":{"title":"第1話","isFree":true,"manuscripts":[{"drmMode":"xor","drmHash":"0123456789abcdef","drmImageUrl":"https://cdn.example.invalid/kw_1.bin"}]}}"#;
    let kadocomi_ch = comic_walker::parse_viewer_json(kadocomi_viewer, &kadocomi_ep_url)
        .expect("KadoComi viewer parses");
    assert_eq!(
        kadocomi_ch.images[0].descramble,
        Some(DescrambleSpec::XorMask {
            key_hex: format!("{:016x}", 0x0123_4567_89ab_cdef_u64),
        }),
        "KadoComi XOR manuscript must attach XorMask"
    );
}

#[test]
fn niconico_parses_synthetic_series_and_xor_frames() {
    let nico_url = Url::parse("https://manga.nicovideo.jp/comic/100001").expect("valid url");
    let nico_html = r#"<html data-age-rating="R15"><head><meta property="og:title" content="Synthetic Sample Series"></head><body>
        <li class="episode_item" data-is-free="true"><a href="/watch/mg900001">第1話</a></li>
        <li class="episode_item" data-point="30"><a href="/watch/mg900002">第2話</a></li>
    </body></html>"#;
    let nico_manga =
        niconico::parse_series_html(nico_html, &nico_url).expect("Niconico series parses");
    assert_eq!(
        nico_manga.chapters[1].access_state,
        ChapterAccessState::Locked,
        "Niconico paid ep Locked"
    );
    let nico_watch = Url::parse("https://manga.nicovideo.jp/watch/mg900001").expect("valid url");
    let nico_frames = r#"{"meta":{"status":200},"data":{"result":[{"meta":{"source_url":"https://cdn.example.invalid/nico_1.enc","drm_hash":"aabbccdd"}}]}}"#;
    let nico_ch =
        niconico::parse_frames_json(nico_frames, &nico_watch).expect("Niconico frames parse");
    assert_eq!(
        nico_ch.images[0].descramble,
        Some(DescrambleSpec::XorMask {
            key_hex: "aabbccdd".to_owned(),
        }),
        "Niconico drm_hash must map to XorMask"
    );
}

#[test]
fn magapoke_gangan_and_urasunday_parse_synthetic_fixtures() {
    let magapoke_url =
        Url::parse("https://pocket.shonenmagazine.com/title/100001").expect("valid url");
    let magapoke_json = r#"{"title_data":{"title_id":100001,"title_name":"Synthetic Sample Series","episode_list":[{"episode_id":900001,"episode_name":"第1話","is_free":true},{"episode_id":900002,"episode_name":"第2話","is_ticket":true,"wait_free_at":"2026-12-06T00:00:00Z"},{"episode_id":900003,"episode_name":"第3話","point":80}]}}"#;
    let magapoke_manga =
        magapoke::parse_title_json(magapoke_json, &magapoke_url).expect("Magapoke title parses");
    assert_eq!(
        magapoke_manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "Magapoke ticket WaitFree"
    );
    assert_eq!(
        magapoke_manga.chapters[2].access_state,
        ChapterAccessState::Locked,
        "Magapoke point Locked"
    );

    let magapoke_ep_url =
        Url::parse("https://pocket.shonenmagazine.com/title/100001/episode/900001")
            .expect("valid url");
    let magapoke_viewer = r#"{"episode":{"episode_name":"第1話","is_free":true,"scramble_seed":99999,"page_list":["https://cdn.example.invalid/mp_1.jpg"]}}"#;
    let magapoke_ch = magapoke::parse_episode_viewer_json(magapoke_viewer, &magapoke_ep_url)
        .expect("Magapoke viewer parses");
    assert!(
        matches!(
            magapoke_ch.images[0].descramble,
            Some(DescrambleSpec::TilePermutation {
                cols: 4,
                rows: 4,
                ..
            })
        ),
        "Magapoke scramble_seed must produce 4x4 TilePermutation"
    );

    let gangan_url = Url::parse("https://www.ganganonline.com/title/100001").expect("valid url");
    let gangan_html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"data":{"default":{"titleId":100001,"titleName":"Synthetic Sample Series","chapters":[{"id":900001,"mainText":"第1話","status":"free"},{"id":900002,"mainText":"第2話","status":"ticket","waitFreeAt":"2026-12-07T00:00:00Z"},{"id":900003,"mainText":"第3話","status":"point","point":50}]}}}}}</script>"#;
    let gangan_manga =
        gangan_online::parse_series_html(gangan_html, &gangan_url).expect("Gangan series parses");
    assert_eq!(gangan_manga.chapters.len(), 3, "Gangan extracts 3 chapters");
    assert_eq!(
        gangan_manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "Gangan ticket WaitFree"
    );
    assert_eq!(
        gangan_manga.chapters[2].access_state,
        ChapterAccessState::Locked,
        "Gangan point Locked"
    );

    let gangan_ch_url =
        Url::parse("https://www.ganganonline.com/title/100001/chapter/900001").expect("valid url");
    let gangan_ch_html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"data":{"titleId":100001,"chapterName":"第1話","isFree":true,"pages":[{"image":{"imageUrl":"https://cdn.example.invalid/gg_1.webp"}}]}}}}</script>"#;
    let gangan_ch = gangan_online::parse_chapter_html(gangan_ch_html, &gangan_ch_url)
        .expect("Gangan chapter parses");
    assert_eq!(gangan_ch.images.len(), 1, "Gangan chapter page extracted");

    let ura_url = Url::parse("https://urasunday.com/title/100001").expect("valid url");
    let ura_html = r#"<html><head><meta property="og:title" content="Synthetic Sample Series"></head><body>
        <div class="chapter"><ul>
            <li data-is-free="true"><a href="/title/100001/900001">第1話</a></li>
            <li data-wait-free="true" data-wait-free-at="2026-12-08T00:00:00Z"><a href="/title/100001/900002">第2話 SPライフ</a></li>
            <li data-access="先読み"><a href="/title/100001/900003">第3話 先読み</a></li>
        </ul></div>
    </body></html>"#;
    let ura_manga =
        urasunday::parse_series_html(ura_html, &ura_url).expect("UraSunday series parses");
    assert_eq!(
        ura_manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "UraSunday SP Life WaitFree"
    );
    assert_eq!(
        ura_manga.chapters[2].access_state,
        ChapterAccessState::Locked,
        "UraSunday early-access Locked"
    );

    let ura_ch_url = Url::parse("https://urasunday.com/title/100001/900001").expect("valid url");
    let ura_ch_html = "<script>const pages = [{src: 'https://cdn.example.invalid/ura_1.jpg'}, {src: 'https://cdn.example.invalid/ura_2.jpg'}];</script>";
    let ura_ch =
        urasunday::parse_chapter_html(ura_ch_html, &ura_ch_url).expect("UraSunday chapter parses");
    assert_eq!(ura_ch.images.len(), 2, "UraSunday extracts 2 chapter pages");
}

#[test]
fn alphapolis_ganma_mangaz_and_mangaplus_parse_synthetic_fixtures() {
    let alpha_url =
        Url::parse("https://www.alphapolis.co.jp/manga/official/100001/200001").expect("valid url");
    let alpha_html = r#"<html><head><meta property="og:title" content="Synthetic Sample Series"></head><body>
        <div class="episode-unit" data-is-free="true"><a href="/manga/official/100001/200001/episode/900001">第1話</a></div>
        <div class="episode-unit" data-rental="true" data-wait-free-at="2026-12-09T00:00:00Z"><a href="/manga/official/100001/200001/episode/900002">第2話</a></div>
    </body></html>"#;
    let alpha_manga =
        alphapolis::parse_series_html(alpha_html, &alpha_url).expect("AlphaPolis series parses");
    assert_eq!(
        alpha_manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "AlphaPolis rental WaitFree"
    );

    let alpha_ch_url =
        Url::parse("https://www.alphapolis.co.jp/manga/official/100001/200001/episode/900001")
            .expect("valid url");
    let alpha_ch_html =
        r#"<script>var _pages = ["https://cdn.example.invalid/alpha_1.jpg"];</script>"#;
    let alpha_ch = alphapolis::parse_chapter_html(alpha_ch_html, &alpha_ch_url)
        .expect("AlphaPolis chapter parses");
    assert_eq!(alpha_ch.images.len(), 1, "AlphaPolis extracts page");

    let ganma_url = Url::parse("https://ganma.jp/web/magazine/synthetic_alias").expect("valid url");
    let ganma_json = r#"{"root":{"title":"Synthetic Sample Series","items":[
        {"id":"s1","title":"第1話","kind":"free","page":{"baseUrl":"https://cdn.example.invalid/g","files":["1.jpg"],"token":"tok=1"}},
        {"id":"s2","title":"第2話","kind":"premium"}
    ]}}"#;
    let ganma_manga = ganma::parse_magazine_json(ganma_json, &ganma_url, "synthetic_alias")
        .expect("GANMA parses");
    assert_eq!(
        ganma_manga.chapters[1].access_state,
        ChapterAccessState::Locked,
        "GANMA premium Locked"
    );
    let ganma_story_url =
        Url::parse("https://ganma.jp/web/viewer/synthetic_alias/s1").expect("valid url");
    let ganma_ch =
        ganma::parse_story_json(ganma_json, &ganma_story_url, "s1").expect("GANMA story parses");
    assert_eq!(
        ganma_ch.images[0].url.as_str(),
        "https://cdn.example.invalid/g/1.jpg?tok=1",
        "GANMA baseUrl + file + token should assemble cleanly"
    );

    let mangaz_series_url =
        Url::parse("https://www.mangaz.com/series/detail/100001").expect("valid url");
    let mangaz_html = r#"<html data-age-rating="18+"><head><meta property="og:title" content="Synthetic Sample Series"></head><body>
        <li class="volume-item" data-is-free="true"><a href="/virgo/view/900001">第1巻</a></li>
    </body></html>"#;
    let mangaz_manga =
        mangaz::parse_series_html(mangaz_html, &mangaz_series_url).expect("MangaZ series parses");
    assert_eq!(
        mangaz_manga.age_rating.as_deref(),
        Some("18+"),
        "MangaZ adult flag maps to 18+"
    );
    let mangaz_viewer_url =
        Url::parse("https://www.mangaz.com/virgo/view/900001").expect("valid url");
    let mangaz_viewer_html = r#"<script id="mangaz-viewer-json" type="application/json">{"title":"第1巻","isFree":true,"Location":{"base":"https://cdn.example.invalid/mz"},"scrambleSeed":777,"Orders":[{"name":"p01.jpg"}]}</script>"#;
    let mangaz_ch = mangaz::parse_viewer_html(mangaz_viewer_html, &mangaz_viewer_url)
        .expect("MangaZ viewer parses");
    assert!(
        matches!(
            mangaz_ch.images[0].descramble,
            Some(DescrambleSpec::TilePermutation {
                cols: 4,
                rows: 4,
                ..
            })
        ),
        "MangaZ scrambleSeed produces 4x4 TilePermutation"
    );
}

#[test]
fn mangaplus_parses_json_and_binary_protobuf_with_xor_and_ticket_states() {
    let series_url =
        Url::parse("https://mangaplus.shueisha.co.jp/titles/100001").expect("valid url");
    let title_json = r##"{"success":{"titleDetailView":{
        "title":{"titleId":100001,"name":"Synthetic Sample Series","author":"Synthetic Author","language":"JAPANESE"},
        "rating":"MATURE",
        "chapterListGroup":[{
            "firstChapterList":[{"chapterId":900001,"name":"#001","subTitle":"Episode 1"}],
            "midChapterList":[{"chapterId":900002,"name":"#002","subTitle":"Episode 2","isTicket":true,"startTimeStamp":1764547200}],
            "lastChapterList":[{"chapterId":900003,"name":"#003","subTitle":"Episode 3","isSubscriptionOnly":true}]
        }]
    }}}"##;
    let manga = mangaplus::parse_title_detail_json(title_json, &series_url)
        .expect("MANGA Plus title detail JSON parses");
    assert_eq!(
        manga.age_rating.as_deref(),
        Some("18+"),
        "MATURE rating maps to 18+"
    );
    assert_eq!(manga.chapters.len(), 3, "all 3 chapters extracted");
    assert_eq!(
        manga.chapters[0].access_state,
        ChapterAccessState::Free,
        "firstChapterList Free"
    );
    assert_eq!(
        manga.chapters[1].access_state,
        ChapterAccessState::WaitFree,
        "ticket chapter WaitFree"
    );
    assert_eq!(
        manga.chapters[2].access_state,
        ChapterAccessState::Locked,
        "subscription chapter Locked"
    );

    let viewer_url =
        Url::parse("https://mangaplus.shueisha.co.jp/viewer/900001").expect("valid url");
    let viewer_json = r##"{"success":{"mangaViewer":{"chapterName":"#001","titleId":100001,"pages":[{"mangaPage":{"imageUrl":"https://cdn.example.invalid/mplus_1.jpg","encryptionKey":"deadbeef01234567"}}]}}}"##;
    let json_ch = mangaplus::parse_manga_viewer_json(viewer_json, &viewer_url)
        .expect("MANGA Plus viewer JSON parses");
    assert_eq!(
        json_ch.images[0].descramble,
        Some(DescrambleSpec::XorMask {
            key_hex: "deadbeef01234567".to_owned(),
        }),
        "MANGA Plus encryptionKey must map to XorMask"
    );

    let pb_bytes = build_synthetic_mangaplus_viewer_protobuf(
        "https://cdn.example.invalid/pb_page_1.jpg",
        "cafebabe11223344",
        "#001",
    );
    let pb_ch = mangaplus::parse_manga_viewer_protobuf(&pb_bytes, &viewer_url)
        .expect("MANGA Plus binary protobuf viewer decodes");
    assert_eq!(pb_ch.name, "#001", "protobuf chapter name decoded");
    assert_eq!(pb_ch.images.len(), 1, "protobuf decoded 1 page");
    assert_eq!(
        pb_ch.images[0].descramble,
        Some(DescrambleSpec::XorMask {
            key_hex: "cafebabe11223344".to_owned(),
        }),
        "protobuf encryption_key must map to XorMask"
    );
}

fn encode_pb_len_field(field_no: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let tag = (u64::from(field_no) << 3) | 2;
    encode_varint(tag, &mut out);
    encode_varint(
        u64::try_from(payload.len()).expect("len fits u64"),
        &mut out,
    );
    out.extend_from_slice(payload);
    out
}

fn encode_varint(mut val: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = u8::try_from(val & 0x7F).expect("masked fits u8");
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

fn build_synthetic_mangaplus_viewer_protobuf(
    image_url: &str,
    encryption_key: &str,
    chapter_name: &str,
) -> Vec<u8> {
    let mut manga_page = Vec::new();
    manga_page.extend_from_slice(&encode_pb_len_field(1, image_url.as_bytes()));
    manga_page.extend_from_slice(&encode_pb_len_field(5, encryption_key.as_bytes()));

    let page = encode_pb_len_field(1, &manga_page);

    let mut viewer = Vec::new();
    viewer.extend_from_slice(&encode_pb_len_field(1, &page));
    viewer.extend_from_slice(&encode_pb_len_field(5, chapter_name.as_bytes()));

    let success = encode_pb_len_field(10, &viewer);
    encode_pb_len_field(1, &success)
}

#[test]
fn all_26_jp_portal_roots_and_pixiv_comic_routes_never_fall_to_generic() {
    let registry = Registry::new().expect("Registry initializes offline");

    for portal in jp_portal_catalog() {
        let root_no_slash = portal.base_url.trim_end_matches('/');
        let root_with_slash = format!("{root_no_slash}/");
        for candidate in [root_no_slash, root_with_slash.as_str()] {
            let url = Url::parse(candidate).expect("valid portal root URL");
            assert_eq!(
                registry.matching_adapter_id(&url),
                Some(portal.id),
                "root URL {candidate} must route directly to built-in adapter {}",
                portal.id
            );
            let host = url.host_str().expect("host").to_ascii_lowercase();
            assert_eq!(
                crate::cms::match_builtin_adapter_id(&host),
                Some(portal.id),
                "CMS built-in match for {host} must route to {}",
                portal.id
            );
        }
    }

    for (raw, expected_kind) in [
        ("https://comic.pixiv.net", UrlKind::WebsiteHome),
        ("https://comic.pixiv.net/", UrlKind::WebsiteHome),
        ("https://comic.pixiv.net/rankings", UrlKind::CatalogPage),
        ("https://comic.pixiv.net/updates", UrlKind::CatalogPage),
        (
            "https://comic.pixiv.net/search?q=sample",
            UrlKind::SearchPage,
        ),
        ("https://comic.pixiv.net/search/sample", UrlKind::SearchPage),
        ("https://comic.pixiv.net/works/100001", UrlKind::MangaDetail),
        (
            "https://comic.pixiv.net/viewer/stories/900001",
            UrlKind::ChapterPage,
        ),
    ] {
        let url = Url::parse(raw).expect("valid pixiv URL");
        assert_eq!(
            registry.matching_adapter_id(&url),
            Some("pixiv_comic"),
            "{raw} must match pixiv_comic adapter"
        );
        let (aid, _, kind) = classify_jp_url(&url).expect("classified as JP portal");
        assert_eq!(aid, "pixiv_comic");
        assert_eq!(kind, expected_kind, "URL kind mismatch for {raw}");
    }
}

#[test]
fn pixiv_comic_parses_catalog_rankings_search_and_episodes_v2_synthetic() {
    let home_url = Url::parse("https://comic.pixiv.net/").expect("valid url");
    let recent_updates_json = r#"{
      "data": {
        "next_page_number": 2,
        "official_works": [
          {
            "id": 100001,
            "name": "Synthetic Sample Series A",
            "author": "Synthetic Author",
            "stories_count": 12,
            "last_story_read_start_at": 1700000000,
            "image": {
              "main_big": "https://cdn.example.invalid/work_100001_big.jpg",
              "thumbnail": "https://cdn.example.invalid/work_100001_thumb.jpg"
            },
            "categories": [{"id": 1, "name": "Fantasy"}],
            "stories": [{"readable": true, "story": {"id": 900012, "short_name": "第12話"}}]
          }
        ]
      }
    }"#;
    let cat = pixiv_comic::parse_catalog_json(recent_updates_json, &home_url, UrlKind::WebsiteHome)
        .expect("recent_updates/v2 JSON parses");
    assert_eq!(cat.site, crate::model::SiteId::known("pixiv_comic"));
    assert_eq!(cat.entries.len(), 1);
    assert_eq!(cat.entries[0].title, "Synthetic Sample Series A");
    assert_eq!(
        cat.entries[0].url.as_str(),
        "https://comic.pixiv.net/works/100001"
    );
    assert_eq!(cat.entries[0].latest_chapter.as_deref(), Some("第12話"));
    assert_eq!(cat.entries[0].chapter_count, Some(12));
    assert_eq!(cat.entries[0].genres, vec!["Fantasy".to_owned()]);
    assert_eq!(
        cat.pagination.next_url.as_ref().map(Url::as_str),
        Some("https://comic.pixiv.net/?page=2")
    );

    let rank_url = Url::parse("https://comic.pixiv.net/rankings").expect("valid url");
    let ranking_json = r#"{
      "data": {
        "ranking": [
          {
            "id": 100002,
            "title": "Synthetic Ranked Series",
            "thumbnail_image_url": "https://cdn.example.invalid/work_100002.jpg",
            "stories_count": 5
          }
        ]
      }
    }"#;
    let rank_cat = pixiv_comic::parse_catalog_json(ranking_json, &rank_url, UrlKind::CatalogPage)
        .expect("rankings/weekly/v3 JSON parses");
    assert_eq!(rank_cat.entries.len(), 1);
    assert_eq!(rank_cat.entries[0].title, "Synthetic Ranked Series");

    let empty_search_url = Url::parse("https://comic.pixiv.net/search?q=nonexistent").unwrap();
    let empty_search = pixiv_comic::parse_catalog_json(
        r#"{"data":{"official_works":[]}}"#,
        &empty_search_url,
        UrlKind::SearchPage,
    )
    .expect("empty search must return empty CatalogPage instead of SOURCE_DETECTION_FAILED");
    assert_eq!(empty_search.entries.len(), 0);
    assert_eq!(empty_search.query.as_deref(), Some("nonexistent"));
}

#[test]
fn pixiv_comic_parses_episodes_v2_synthetic() {
    let work_url = Url::parse("https://comic.pixiv.net/works/100001").unwrap();
    let episodes_v2_json = r#"{
      "data": {
        "episodes": [
          {
            "state": "not_readable",
            "episode": {
              "id": 900003,
              "numbering_title": "第3話",
              "sub_title": "Synthetic Ep 3",
              "viewer_path": "/viewer/stories/900003",
              "sales_type": "paid",
              "is_purchased": false,
              "state": "not_readable"
            }
          },
          {
            "state": "wait_free",
            "episode": {
              "id": 900002,
              "numbering_title": "第2話",
              "sub_title": "",
              "viewer_path": "/viewer/stories/900002",
              "sales_type": "wait_free",
              "is_purchased": false,
              "state": "wait_free"
            }
          },
          {
            "state": "readable",
            "episode": {
              "id": 900001,
              "numbering_title": "第1話",
              "sub_title": "Prologue",
              "viewer_path": "/viewer/stories/900001",
              "sales_type": "free",
              "is_purchased": false,
              "state": "readable"
            }
          }
        ]
      }
    }"#;
    let eps = pixiv_comic::parse_episodes_json(episodes_v2_json, &work_url)
        .expect("episodes/v2 JSON parses");
    assert_eq!(eps.len(), 3);
    assert_eq!(eps[0].access_state, ChapterAccessState::Free);
    assert_eq!(eps[0].name, "第1話 Prologue");
    assert_eq!(eps[1].access_state, ChapterAccessState::WaitFree);
    assert_eq!(eps[2].access_state, ChapterAccessState::Locked);
}

#[test]
fn ganma_catalog_json_parses_and_filters_search_synthetic() {
    let search_url = Url::parse("https://ganma.jp/web/search?word=alpha").unwrap();
    let payload = r#"{
      "root": [
        {
          "alias": "synthetic_alpha",
          "title": "Synthetic Alpha Story",
          "rectangleImage": {"url": "https://cdn.example.invalid/ganma_a.jpg"}
        },
        {
          "alias": "synthetic_beta",
          "title": "Synthetic Beta Story",
          "rectangleImage": {"url": "https://cdn.example.invalid/ganma_b.jpg"}
        }
      ]
    }"#;
    let cat = ganma::parse_catalog_json(payload, &search_url, UrlKind::SearchPage)
        .expect("GANMA catalog JSON parses");
    assert_eq!(cat.entries.len(), 1);
    assert_eq!(cat.entries[0].title, "Synthetic Alpha Story");
    assert_eq!(
        cat.entries[0].url.as_str(),
        "https://ganma.jp/web/magazine/synthetic_alpha"
    );
}

#[test]
fn wave2_jp_fixes_niconico_prefix_prev_next_and_magapoke_dynamic_grid() {
    // [3.1] strip_prefix("mg") strips only one "mg" prefix, never arbitrary leading 'm'/'g' chars.
    let nico_mg = Url::parse("https://manga.nicovideo.jp/watch/mg900001").unwrap();
    let nico_double = Url::parse("https://manga.nicovideo.jp/watch/mgmg123").unwrap();
    let nico_m = Url::parse("https://manga.nicovideo.jp/watch/m777").unwrap();
    assert_eq!(
        niconico::extract_watch_id(&nico_mg).as_deref(),
        Some("900001")
    );
    assert_eq!(
        niconico::extract_watch_id(&nico_double).as_deref(),
        Some("mg123")
    );
    assert_eq!(niconico::extract_watch_id(&nico_m).as_deref(), Some("m777"));

    // [3.2] GANMA parse_story_json derives prev/next and manga_url from items.
    let story_url = Url::parse("https://ganma.jp/web/viewer/syn_alias/s2").unwrap();
    let ganma_json = r#"{
        "root": {
            "alias": "syn_alias",
            "items": [
                {"id": "s1", "title": "第1話", "isFree": true, "page": {"baseUrl": "https://cdn.example.invalid/s1", "files": ["1.jpg"]}},
                {"id": "s2", "title": "第2話", "isFree": true, "page": {"baseUrl": "https://cdn.example.invalid/s2", "files": ["1.jpg"]}},
                {"id": "s3", "title": "第3話", "isFree": true, "page": {"baseUrl": "https://cdn.example.invalid/s3", "files": ["1.jpg"]}}
            ]
        }
    }"#;
    let ch = ganma::parse_story_json(ganma_json, &story_url, "s2").unwrap();
    assert_eq!(
        ch.prev.as_ref().map(Url::as_str),
        Some("https://ganma.jp/web/viewer/syn_alias/s1")
    );
    assert_eq!(
        ch.next.as_ref().map(Url::as_str),
        Some("https://ganma.jp/web/viewer/syn_alias/s3")
    );
    assert_eq!(
        ch.manga_url.as_ref().map(Url::as_str),
        Some("https://ganma.jp/web/magazine/syn_alias")
    );

    // [3.2] AlphaPolis & UraSunday extract prev/next links from HTML.
    let alpha_url =
        Url::parse("https://www.alphapolis.co.jp/manga/official/100/200/episode/2").unwrap();
    let alpha_html = r#"<html><head><title>Ep 2</title></head><body>
        <a class="prev-btn" href="/manga/official/100/200/episode/1">前の話</a>
        <a class="next-btn" href="/manga/official/100/200/episode/3">次の話</a>
        <script>var _pages = ["https://cdn.example.invalid/p1.jpg"];</script>
    </body></html>"#;
    let alpha_ch = alphapolis::parse_chapter_html(alpha_html, &alpha_url).unwrap();
    assert_eq!(
        alpha_ch.prev.as_ref().map(Url::as_str),
        Some("https://www.alphapolis.co.jp/manga/official/100/200/episode/1")
    );
    assert_eq!(
        alpha_ch.next.as_ref().map(Url::as_str),
        Some("https://www.alphapolis.co.jp/manga/official/100/200/episode/3")
    );

    let ura_url = Url::parse("https://urasunday.com/title/100/2002").unwrap();
    let ura_html = r#"<html><head><title>Ch 2</title></head><body>
        <link rel="prev" href="/title/100/2001" />
        <link rel="next" href="/title/100/2003" />
        <script>const pages = ["https://cdn.example.invalid/u1.jpg"];</script>
    </body></html>"#;
    let ura_ch = urasunday::parse_chapter_html(ura_html, &ura_url).unwrap();
    assert_eq!(
        ura_ch.prev.as_ref().map(Url::as_str),
        Some("https://urasunday.com/title/100/2001")
    );
    assert_eq!(
        ura_ch.next.as_ref().map(Url::as_str),
        Some("https://urasunday.com/title/100/2003")
    );

    // [3.4] Magapoke reads dynamic cols/rows when present instead of hardcoding 4x4.
    let mp_url = Url::parse("https://pocket.shonenmagazine.com/title/100/episode/200").unwrap();
    let mp_json = r#"{
        "episode": {
            "episode_name": "第1話",
            "cols": 5,
            "rows": 3,
            "page_list": [
                {"url": "https://cdn.example.invalid/mp1.jpg", "seed": 42}
            ]
        }
    }"#;
    let mp_ch = magapoke::parse_episode_viewer_json(mp_json, &mp_url).unwrap();
    assert!(matches!(
        mp_ch.images[0].descramble,
        Some(DescrambleSpec::TilePermutation {
            cols: 5,
            rows: 3,
            ref order,
            ..
        }) if order.len() == 15
    ));
}
