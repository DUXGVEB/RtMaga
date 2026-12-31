use std::io::Write;

use flate2::Compression;
use flate2::write::GzEncoder;
use mangacore::url_extension::{
    ExtensionFormatKind, ParsedExtensionPayload, UrlExtensionError, UrlRouteDecision,
    classify_source_bar_url, discover_index_urls_from_html, github_repo_probe_urls,
    parse_extension_bytes, rewrite_code_host_to_raw,
};
use prost::Message;
use url::Url;

#[derive(Clone, PartialEq, Message)]
struct TestProtoRoot {
    #[prost(message, repeated, tag = "1")]
    extensions: Vec<TestProtoExt>,
}

#[derive(Clone, PartialEq, Message)]
struct TestProtoExt {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "2")]
    pkg: String,
    #[prost(string, tag = "3")]
    version: String,
    #[prost(int64, tag = "4")]
    code: i64,
    #[prost(string, tag = "5")]
    lang: String,
    #[prost(string, tag = "6")]
    apk: String,
    #[prost(int32, tag = "7")]
    content_warning: i32,
    #[prost(message, repeated, tag = "8")]
    sources: Vec<TestProtoSrc>,
}

#[derive(Clone, PartialEq, Message)]
struct TestProtoSrc {
    #[prost(int64, tag = "1")]
    id: i64,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    base_url: String,
}

#[derive(Clone, PartialEq, Message)]
struct ShiftedProtoRoot {
    #[prost(message, repeated, tag = "2")]
    items: Vec<ShiftedProtoItem>,
}

#[derive(Clone, PartialEq, Message)]
struct ShiftedProtoItem {
    #[prost(string, tag = "1")]
    title: String,
    #[prost(string, tag = "4")]
    lang: String,
    #[prost(message, repeated, tag = "9")]
    targets: Vec<ShiftedProtoTarget>,
}

#[derive(Clone, PartialEq, Message)]
struct ShiftedProtoTarget {
    #[prost(string, tag = "2")]
    label: String,
    #[prost(string, tag = "5")]
    endpoint: String,
}

fn must_url(raw: &str) -> Url {
    Url::parse(raw).expect("valid synthetic test URL")
}

#[test]
fn phase0_classifier_separates_routes_without_network() {
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/index.pb")),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/repo/index.min.json")),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/sources.json")),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/versioning.json")),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/repo.json")),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url(
            "https://raw.githubusercontent.com/demo/ext/main/custom.js"
        )),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://github.com/demo/ext-repo")),
        UrlRouteDecision::ExtensionRepoPage
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/pkg/ext.apk")),
        UrlRouteDecision::UnsupportedBinaryPackage
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/pkg/ext.aix")),
        UrlRouteDecision::UnsupportedBinaryPackage
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/pkg/ext.wasm")),
        UrlRouteDecision::UnsupportedBinaryPackage
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://site.example/")),
        UrlRouteDecision::RegularSourceSite
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://site.example/manga/sky-blade")),
        UrlRouteDecision::DirectContent
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://site.example/extensions")),
        UrlRouteDecision::AmbiguousWeb
    );
}

#[test]
fn rewrites_github_blob_and_discovers_html_index_links() {
    let blob = must_url("https://github.com/demo/repo/blob/main/index.min.json");
    let raw = rewrite_code_host_to_raw(&blob).expect("github blob rewrite");
    assert_eq!(
        raw.as_str(),
        "https://raw.githubusercontent.com/demo/repo/main/index.min.json"
    );

    let probes = github_repo_probe_urls(&must_url("https://github.com/demo/repo"));
    assert!(!probes.is_empty(), "expected fallback raw probes");
    assert!(
        probes[0].as_str().ends_with("/repo/index.pb"),
        "index.pb must be prioritized first"
    );

    let html = r#"
        <html><body>
          <a href="https://repo.example/index.json">Fallback</a>
          <code>https://repo.example/index.pb</code>
          <a href="http://127.0.0.1/index.min.json">Local SSRF</a>
        </body></html>
    "#;
    let found = discover_index_urls_from_html(html, &must_url("https://repo.example/"));
    assert_eq!(found.len(), 2, "must filter SSRF and keep valid links");
    assert_eq!(found[0].as_str(), "https://repo.example/index.pb");
    assert_eq!(found[1].as_str(), "https://repo.example/index.json");
}

#[test]
fn parses_gzipped_and_raw_protobuf_binary_index() {
    let root = TestProtoRoot {
        extensions: vec![
            TestProtoExt {
                name: "Sky Pack".to_owned(),
                pkg: "org.example.ext.en.sky".to_owned(),
                version: "1.0.0".to_owned(),
                code: 100,
                lang: "en".to_owned(),
                apk: "sky.apk".to_owned(),
                content_warning: 1,
                sources: vec![
                    TestProtoSrc {
                        id: 1,
                        name: "Sky Reader".to_owned(),
                        base_url: "https://sky.example/".to_owned(),
                    },
                    TestProtoSrc {
                        id: 2,
                        name: "SSRF Evil".to_owned(),
                        base_url: "http://127.0.0.1:8080/".to_owned(),
                    },
                ],
            },
            TestProtoExt {
                name: "Night Pack".to_owned(),
                pkg: "org.example.ext.ja.night".to_owned(),
                version: "1.1.0".to_owned(),
                code: 110,
                lang: "ja".to_owned(),
                apk: "night.apk".to_owned(),
                content_warning: 3,
                sources: vec![TestProtoSrc {
                    id: 3,
                    name: "Night Comics".to_owned(),
                    base_url: "https://night.example".to_owned(),
                }],
            },
        ],
    };

    let raw_pb = root.encode_to_vec();
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw_pb).expect("write gzip payload");
    let gz_pb = enc.finish().expect("finish gzip payload");

    let parsed = parse_extension_bytes(&gz_pb, &must_url("https://repo.example/index.pb"))
        .expect("gzipped index.pb should parse");
    let ParsedExtensionPayload::Sources {
        format_kind,
        sources,
        ..
    } = parsed
    else {
        panic!("expected Sources variant");
    };
    assert_eq!(format_kind, ExtensionFormatKind::ProtoBinaryIndex);
    assert_eq!(sources.len(), 2, "must drop loopback SSRF URL");
    assert_eq!(sources[0].base_url, "https://sky.example");
    assert_eq!(sources[0].display_name, "Sky Reader");
    assert_eq!(sources[0].lang, "en");
    assert!(!sources[0].is_nsfw);
    assert_eq!(sources[1].base_url, "https://night.example");
    assert!(sources[1].is_nsfw);
}

#[test]
fn wire_walker_extracts_sources_from_shifted_protobuf_tags() {
    let shifted = ShiftedProtoRoot {
        items: vec![ShiftedProtoItem {
            title: "Shifted Source".to_owned(),
            lang: "vi".to_owned(),
            targets: vec![ShiftedProtoTarget {
                label: "Shifted Reader".to_owned(),
                endpoint: "https://shifted.example".to_owned(),
            }],
        }],
    };
    let bytes = shifted.encode_to_vec();
    let parsed = parse_extension_bytes(&bytes, &must_url("https://repo.example/index.pb"))
        .expect("wire walker must recover shifted tags");
    let ParsedExtensionPayload::Sources { sources, .. } = parsed else {
        panic!("expected Sources");
    };
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].base_url, "https://shifted.example");
    assert_eq!(sources[0].display_name, "Shifted Reader");
    assert_eq!(sources[0].lang, "vi");
}

#[test]
fn parses_nested_and_flat_json_indexes() {
    let nested_json = r#"[
        {
            "name": "Multi Pack",
            "lang": "en",
            "nsfw": 0,
            "sources": [
                { "name": "Alpha", "lang": "en", "baseUrl": "https://alpha.example/" },
                { "name": "Alpha Dup", "lang": "en", "baseUrl": "https://ALPHA.EXAMPLE" }
            ]
        }
    ]"#;
    let res = parse_extension_bytes(
        nested_json.as_bytes(),
        &must_url("https://repo.example/index.min.json"),
    )
    .expect("nested json");
    let ParsedExtensionPayload::Sources {
        format_kind,
        sources,
        ..
    } = res
    else {
        panic!("expected Sources");
    };
    assert_eq!(format_kind, ExtensionFormatKind::NestedSourcesJson);
    assert_eq!(sources.len(), 1, "canonical host dedupe");
    assert_eq!(sources[0].base_url, "https://alpha.example");

    let flat_json = r#"[
        { "name": "Comic One", "baseUrl": "https://one.example", "lang": "vi", "isNsfw": false, "isManga": true },
        { "name": "Video Only", "baseUrl": "https://video.example", "lang": "en", "isManga": false }
    ]"#;
    let res = parse_extension_bytes(
        flat_json.as_bytes(),
        &must_url("https://repo.example/manga_index.json"),
    )
    .expect("flat json");
    let ParsedExtensionPayload::Sources { sources, .. } = res else {
        panic!("expected Sources");
    };
    assert_eq!(sources.len(), 1, "must skip non-manga entries");
    assert_eq!(sources[0].base_url, "https://one.example");
}

#[test]
fn parses_catalog_meta_repo_and_static_script_formats() {
    let catalog_obj = r#"{
        "listName": "Catalog Hub",
        "sources": [
            { "name": "Web A", "website": "https://weba.example", "languages": ["en"], "rating": 0 },
            { "name": "Web B", "websiteBaseURL": "https://webb.example", "language": "ja", "contentRating": "ADULT" }
        ]
    }"#;
    let res = parse_extension_bytes(
        catalog_obj.as_bytes(),
        &must_url("https://repo.example/sources.json"),
    )
    .expect("catalog object json");
    let ParsedExtensionPayload::Sources {
        repo_name,
        format_kind,
        sources,
    } = res
    else {
        panic!("expected Sources");
    };
    assert_eq!(repo_name.as_deref(), Some("Catalog Hub"));
    assert_eq!(format_kind, ExtensionFormatKind::CatalogObjectJson);
    assert_eq!(sources.len(), 2);
    assert!(sources[1].is_nsfw);

    let meta_repo = r#"{
        "name": "Meta Repo",
        "pluginLists": [
            "https://repo.example/plugins.json",
            "http://127.0.0.1/latest/meta-data"
        ]
    }"#;
    let res = parse_extension_bytes(
        meta_repo.as_bytes(),
        &must_url("https://repo.example/repo.json"),
    )
    .expect("meta repo json");
    let ParsedExtensionPayload::SubIndexUrls { repo_name, urls } = res else {
        panic!("expected SubIndexUrls");
    };
    assert_eq!(repo_name.as_deref(), Some("Meta Repo"));
    assert_eq!(urls, vec!["https://repo.example/plugins.json".to_owned()]);

    let script = r#"
        class DemoSource {
            name = "Script Reader";
            lang = "en";
            apiBaseUrl = "https://scriptsite.example";
        }
    "#;
    let res = parse_extension_bytes(
        script.as_bytes(),
        &must_url("https://raw.githubusercontent.com/demo/ext/main/source.js"),
    )
    .expect("static script extraction");
    let ParsedExtensionPayload::Sources {
        format_kind,
        sources,
        ..
    } = res
    else {
        panic!("expected Sources");
    };
    assert_eq!(format_kind, ExtensionFormatKind::SingleTextManifest);
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].base_url, "https://scriptsite.example");
}

#[test]
fn detects_package_only_index_and_blocks_gzip_bomb() {
    let pkg_only = r#"[
        { "id": "en.sample", "name": "Sample", "url": "https://repo.example/sources/en.sample.aix" }
    ]"#;
    let res = parse_extension_bytes(
        pkg_only.as_bytes(),
        &must_url("https://repo.example/index.min.json"),
    )
    .expect("package-only index should return typed notice");
    assert!(matches!(
        res,
        ParsedExtensionPayload::NoExternalUrlsInIndex { entry_count: 1, .. }
    ));

    let zeros = vec![0u8; 33 * 1024 * 1024];
    let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&zeros).expect("compress zeros");
    let bomb = enc.finish().expect("finish gzip bomb");
    let err = parse_extension_bytes(&bomb, &must_url("https://repo.example/index.pb"))
        .expect_err("gzip bomb must fail");
    assert_eq!(err, UrlExtensionError::PayloadTooLarge);
}

#[derive(Clone, PartialEq, Message)]
struct TestV2Envelope {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(message, optional, tag = "4")]
    meta: Option<TestV2Meta>,
    #[prost(message, optional, tag = "101")]
    catalog: Option<TestV2Catalog>,
}

#[derive(Clone, PartialEq, Message)]
struct TestV2Meta {
    #[prost(string, tag = "1")]
    website: String,
    #[prost(string, tag = "2")]
    chat_url: String,
}

#[derive(Clone, PartialEq, Message)]
struct TestV2Catalog {
    #[prost(message, repeated, tag = "1")]
    extensions: Vec<TestV2Ext>,
}

#[derive(Clone, PartialEq, Message)]
struct TestV2Ext {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(string, tag = "4")]
    lang: String,
    #[prost(int32, tag = "7")]
    content_warning: i32,
    #[prost(message, repeated, tag = "8")]
    sources: Vec<TestV2Src>,
}

#[derive(Clone, PartialEq, Message)]
struct TestV2Src {
    #[prost(int64, tag = "1")]
    id: i64,
    #[prost(string, tag = "2")]
    name: String,
    #[prost(string, tag = "3")]
    lang: String,
    #[prost(string, tag = "4")]
    base_url: String,
}

#[test]
fn parses_v2_envelope_protobuf_and_ignores_repo_meta_links() {
    let env = TestV2Envelope {
        name: "Demo Store".to_owned(),
        meta: Some(TestV2Meta {
            website: "https://hub.example".to_owned(),
            chat_url: "https://chat.example/invite".to_owned(),
        }),
        catalog: Some(TestV2Catalog {
            extensions: vec![TestV2Ext {
                name: "Multi Reader".to_owned(),
                lang: "all".to_owned(),
                content_warning: 1,
                sources: vec![
                    TestV2Src {
                        id: 10,
                        name: "Reader EN".to_owned(),
                        lang: "en".to_owned(),
                        base_url: "https://reader-en.example".to_owned(),
                    },
                    TestV2Src {
                        id: 11,
                        name: "Reader VI".to_owned(),
                        lang: "vi".to_owned(),
                        base_url: "https://reader-vi.example".to_owned(),
                    },
                ],
            }],
        }),
    };
    let raw_pb = env.encode_to_vec();
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw_pb).expect("write v2 gzip");
    let gz = enc.finish().expect("finish v2 gzip");

    let parsed = parse_extension_bytes(&gz, &must_url("https://repo.example/index.pb"))
        .expect("v2 envelope must parse");
    let ParsedExtensionPayload::Sources {
        repo_name,
        format_kind,
        sources,
    } = parsed
    else {
        panic!("expected Sources");
    };
    assert_eq!(repo_name.as_deref(), Some("Demo Store"));
    assert_eq!(format_kind, ExtensionFormatKind::ProtoBinaryIndex);
    assert_eq!(
        sources.len(),
        2,
        "must exclude tag 4 meta website/chat links"
    );
    assert_eq!(sources[0].base_url, "https://reader-en.example");
    assert_eq!(sources[0].lang, "en");
    assert_eq!(sources[1].base_url, "https://reader-vi.example");
    assert_eq!(sources[1].lang, "vi");
}

#[test]
fn classifies_forge_branches_json_gz_pages_and_unwraps_deeplink_urls() {
    use mangacore::url_extension::{
        repo_probe_urls, sibling_index_probe_urls, unwrap_embedded_extension_url,
    };

    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/v2/extensions.json")),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://repo.example/repo/index.json.gz")),
        UrlRouteDecision::ExtensionIndexDirect
    );
    assert_eq!(
        classify_source_bar_url(&must_url(
            "https://forge.example/demo/ext-repo/src/branch/main"
        )),
        UrlRouteDecision::ExtensionRepoPage
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://demo.pages.example/")),
        UrlRouteDecision::AmbiguousWeb
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://demo.pages.example/manga-extensions")),
        UrlRouteDecision::AmbiguousWeb
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://extensions.site.example/")),
        UrlRouteDecision::AmbiguousWeb
    );
    assert_eq!(
        classify_source_bar_url(&must_url("https://site.example/ext-repo")),
        UrlRouteDecision::AmbiguousWeb
    );

    let forge_src = must_url("https://forge.example/demo/ext-repo/src/branch/main/index.min.json");
    let forge_raw = rewrite_code_host_to_raw(&forge_src).expect("forge src branch rewrite");
    assert_eq!(
        forge_raw.as_str(),
        "https://forge.example/demo/ext-repo/raw/branch/main/index.min.json"
    );

    let forge_probes = repo_probe_urls(&must_url(
        "https://forge.example/demo/ext-repo/src/branch/repo",
    ));
    assert!(
        forge_probes
            .iter()
            .any(|u| u.as_str().ends_with("/raw/branch/repo/index.min.json")),
        "forge probe should cover branch"
    );

    let gh_probes = github_repo_probe_urls(&must_url("https://github.com/demo/repo"));
    assert!(
        gh_probes
            .iter()
            .any(|u| u.as_str().ends_with("/master/index.min.json")),
        "github probes should cover master branch"
    );

    let siblings = sibling_index_probe_urls(&must_url("https://demo.pages.example/extensions"));
    assert!(
        siblings
            .iter()
            .any(|u| u.as_str() == "https://demo.pages.example/extensions/index.min.json"),
        "sibling probes must check index.min.json under page path"
    );

    assert_eq!(
        unwrap_embedded_extension_url(
            "readerapp://add-repo?url=https%3A%2F%2Frepo.example%2Findex.min.json"
        )
        .as_deref(),
        Some("https://repo.example/index.min.json")
    );
    assert_eq!(
        unwrap_embedded_extension_url("readerapp://add-repo?url=javascript:alert(1)"),
        None
    );

    let html = r#"
        <html><body>
          <a href="readerapp://add-repo?url=https%3A%2F%2Frepo.example%2Findex.min.json">Add</a>
        </body></html>
    "#;
    let discovered = discover_index_urls_from_html(html, &must_url("https://demo.pages.example/"));
    assert_eq!(discovered.len(), 1);
    assert_eq!(
        discovered[0].as_str(),
        "https://repo.example/index.min.json"
    );
}

#[test]
fn parses_multi_mirror_array_urls_and_wrapped_catalog_objects() {
    let multi_mirror_json = r#"[
        {
            "name": "Mirror Pack",
            "lang": "vi",
            "sources": [
                {
                    "name": "Dual Site",
                    "lang": "vi",
                    "baseUrl": "https://primary.example, https://mirror.example"
                },
                {
                    "name": "Array Site",
                    "lang": "en",
                    "baseUrls": ["https://array-one.example", "https://array-two.example"]
                }
            ]
        }
    ]"#;
    let parsed = parse_extension_bytes(
        multi_mirror_json.as_bytes(),
        &must_url("https://repo.example/index.min.json"),
    )
    .expect("multi-mirror and array URLs must parse");
    let ParsedExtensionPayload::Sources { sources, .. } = parsed else {
        panic!("expected Sources");
    };
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0].base_url, "https://primary.example");
    assert_eq!(sources[1].base_url, "https://array-one.example");

    let wrapped_obj = r#"{
        "name": "Wrapped Hub",
        "data": [
            { "name": "Domain Only", "domain": "domain-site.example", "lang": "en" },
            { "name": "Home Only", "homepage": "https://home-site.example/", "lang": "ja" }
        ]
    }"#;
    let parsed_wrapped = parse_extension_bytes(
        wrapped_obj.as_bytes(),
        &must_url("https://repo.example/catalog.json"),
    )
    .expect("wrapped data array must parse");
    let ParsedExtensionPayload::Sources {
        repo_name,
        sources: wrapped_sources,
        ..
    } = parsed_wrapped
    else {
        panic!("expected Sources");
    };
    assert_eq!(repo_name.as_deref(), Some("Wrapped Hub"));
    assert_eq!(wrapped_sources.len(), 2);
    assert_eq!(wrapped_sources[0].base_url, "https://domain-site.example");
    assert_eq!(wrapped_sources[1].base_url, "https://home-site.example");

    let pointer_obj = r#"{
        "name": "Pointer Repo",
        "sourcesUrl": "https://repo.example/nested/sources.json"
    }"#;
    let parsed_ptr = parse_extension_bytes(
        pointer_obj.as_bytes(),
        &must_url("https://repo.example/repo.json"),
    )
    .expect("sourcesUrl sub-index pointer must parse");
    let ParsedExtensionPayload::SubIndexUrls { repo_name, urls } = parsed_ptr else {
        panic!("expected SubIndexUrls");
    };
    assert_eq!(repo_name.as_deref(), Some("Pointer Repo"));
    assert_eq!(
        urls,
        vec!["https://repo.example/nested/sources.json".to_owned()]
    );
}
