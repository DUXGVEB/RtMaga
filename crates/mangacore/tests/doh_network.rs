use mangacore::url_manga::build_http_client_with_network;
use mangacore::{
    DohConfig, HttpClient, HttpPolicy, ProxyConfig, ProxyEndpoint, ProxyProtocol,
    build_doh_resolver, network_provider_catalog,
};

#[test]
fn build_doh_resolver_handles_disabled_valid_and_fail_closed_states() {
    let disabled = DohConfig::default();
    assert!(
        build_doh_resolver(&disabled)
            .expect("disabled DoH must succeed")
            .is_none(),
        "disabled DoH must not attach a resolver"
    );

    let enabled_cf = DohConfig {
        enabled: true,
        provider_id: "cloudflare".to_owned(),
        profile_id: "default".to_owned(),
        custom_profile_id: None,
        allow_system_fallback: false,
    };
    assert!(
        build_doh_resolver(&enabled_cf)
            .expect("valid DoH must succeed")
            .is_some(),
        "enabled DoH must return a resolver"
    );

    let nextdns_fail_closed = DohConfig {
        enabled: true,
        provider_id: "nextdns".to_owned(),
        profile_id: "custom".to_owned(),
        custom_profile_id: None,
        allow_system_fallback: false,
    };
    assert!(
        build_doh_resolver(&nextdns_fail_closed).is_err(),
        "NextDNS without profile ID must fail closed when fallback is disabled"
    );

    let nextdns_fallback = DohConfig {
        allow_system_fallback: true,
        ..nextdns_fail_closed
    };
    assert!(
        build_doh_resolver(&nextdns_fallback)
            .expect("NextDNS without profile ID falls back when allowed")
            .is_none(),
        "NextDNS without profile ID must fall back to system DNS when fallback is enabled"
    );
}

#[test]
fn catalog_removes_discontinued_mullvad_and_sanitizes_legacy_configs() {
    let catalog = network_provider_catalog();
    assert!(
        catalog.len() >= 6,
        "catalog must keep all live public DNS providers"
    );
    assert!(
        !catalog.iter().any(|p| p.id == "mullvad"),
        "discontinued Mullvad Public DNS must not appear in catalog"
    );
    for expected in [
        "cloudflare",
        "adguard",
        "quad9",
        "controld",
        "google",
        "nextdns",
    ] {
        assert!(
            catalog.iter().any(|p| p.id == expected),
            "expected live provider {expected} in catalog"
        );
    }

    for provider in &catalog {
        for profile in &provider.profiles {
            let cfg = DohConfig {
                enabled: true,
                provider_id: provider.id.clone(),
                profile_id: profile.id.clone(),
                custom_profile_id: provider.requires_account_id.then(|| "abc123".to_owned()),
                allow_system_fallback: false,
            };
            let ep = cfg.resolve_endpoint().expect("catalog entry must resolve");
            assert!(
                !ep.bootstrap_ips.is_empty(),
                "provider {} profile {} must have bootstrap IPs",
                provider.id,
                profile.id
            );
        }
    }

    let legacy_mullvad = DohConfig {
        enabled: true,
        provider_id: "mullvad".to_owned(),
        profile_id: "adblock".to_owned(),
        custom_profile_id: None,
        allow_system_fallback: false,
    }
    .sanitized();
    assert_eq!(
        legacy_mullvad.provider_id, "cloudflare",
        "legacy discontinued mullvad config must sanitize to cloudflare"
    );
    assert_eq!(
        legacy_mullvad.profile_id, "default",
        "legacy discontinued mullvad profile must sanitize to default"
    );
}

#[test]
fn url_manga_http_client_respects_doh_and_proxy_fail_closed_settings() {
    let cf_doh = DohConfig {
        enabled: true,
        provider_id: "cloudflare".to_owned(),
        profile_id: "default".to_owned(),
        custom_profile_id: None,
        allow_system_fallback: false,
    };
    let direct_proxy = ProxyConfig::default();
    assert!(
        build_http_client_with_network(&cf_doh, &direct_proxy).is_ok(),
        "url_manga client must build cleanly with Cloudflare DoH enabled"
    );

    let broken_doh = DohConfig {
        enabled: true,
        provider_id: "nextdns".to_owned(),
        profile_id: "custom".to_owned(),
        custom_profile_id: None,
        allow_system_fallback: false,
    };
    assert!(
        build_http_client_with_network(&broken_doh, &direct_proxy).is_err(),
        "url_manga client must fail closed when DoH is invalid and fallback is disabled"
    );

    let broken_proxy = ProxyConfig {
        enabled: true,
        default_proxy: ProxyEndpoint {
            protocol: ProxyProtocol::Socks5,
            host: String::new(),
            port: 1080,
            username: None,
            password: None,
        },
        allow_direct_fallback: false,
        domain_rules: Vec::new(),
    };
    assert!(
        build_http_client_with_network(&DohConfig::default(), &broken_proxy).is_err(),
        "url_manga client must fail closed when proxy is enabled with empty host"
    );

    let fallback_proxy = ProxyConfig {
        allow_direct_fallback: true,
        ..broken_proxy
    };
    assert!(
        build_http_client_with_network(&cf_doh, &fallback_proxy).is_ok(),
        "url_manga client must fall back to direct DoH when proxy fallback is allowed"
    );
}

#[test]
fn http_client_switches_doh_providers_cleanly() {
    let client = HttpClient::with_policy(HttpPolicy::default()).expect("default HttpClient");
    assert!(!client.doh_config().enabled, "DoH starts disabled");

    let next = DohConfig {
        enabled: true,
        provider_id: "google".to_owned(),
        profile_id: "default".to_owned(),
        custom_profile_id: None,
        allow_system_fallback: false,
    };
    client.set_doh_config(next.clone());
    assert_eq!(
        client.doh_config(),
        next,
        "DoH config must update immediately"
    );
    assert!(
        client.is_direct_client_ready(),
        "direct client must be ready after switching to Google DoH"
    );
}

#[test]
fn vpn_active_defers_doh_and_cn_jp_helpers_work() {
    let broken_doh = DohConfig {
        enabled: true,
        provider_id: "nextdns".to_owned(),
        profile_id: "custom".to_owned(),
        custom_profile_id: None,
        allow_system_fallback: false,
    };
    let vpn_ctx = mangacore::url_manga::UrlMangaNetworkContext {
        vpn_active: true,
        system_proxy_url: None,
        ..Default::default()
    };
    assert!(
        mangacore::doh::build_doh_resolver_for_context(
            &broken_doh,
            mangacore::doh::DohRoutingContext::SystemVpnActive
        )
        .expect("vpn active must defer to system vpn resolver")
        .is_none(),
        "VPN mode must not install in-app DoH override over tun0"
    );
    assert!(
        mangacore::url_manga::build_http_client_with_context(
            &broken_doh,
            &ProxyConfig::default(),
            &vpn_ctx
        )
        .is_ok(),
        "url_manga client must build cleanly when VPN is active even if in-app DoH is unconfigured"
    );

    let client = HttpClient::with_policy(HttpPolicy::default()).expect("default HttpClient");
    client.set_doh_config(broken_doh);
    assert!(
        !client.is_direct_client_ready(),
        "fail-closed direct client is unavailable without VPN"
    );
    client.rebuild_for_network_change(mangacore::doh::DohRoutingContext::SystemVpnActive, None);
    assert!(
        client.is_direct_client_ready(),
        "rebuilding for active VPN restores direct client using VPN tunnel DNS"
    );

    assert!(
        mangacore::url_manga::adaptive_accept_language("https://reader.example.jp/comic/1")
            .starts_with("ja-JP")
    );
    assert!(
        mangacore::url_manga::adaptive_accept_language("https://reader.example.cn/manhua/1")
            .starts_with("zh-CN")
    );
    assert!(
        mangacore::url_manga::adaptive_accept_language("https://reader.example.tw/comic/1")
            .starts_with("zh-TW")
    );

    assert_eq!(
        mangacore::url_manga::meta::extract_chapter_number_str("第十二話 決戦"),
        Some(12.0)
    );
    assert_eq!(
        mangacore::url_manga::meta::extract_chapter_number_str("第百二十三话"),
        Some(123.0)
    );
    assert_eq!(
        mangacore::url_manga::meta::extract_chapter_number_str("第三十章"),
        Some(30.0)
    );

    let base = url::Url::parse("https://reader.example.cn/chapter/12").expect("url");
    let html = r#"<html><body>
        <img data-echo="/p/001.jpg" width="800" height="1200">
        <img data-actualsrc="/p/002.jpg" width="800" height="1200">
        <img data-real-src="/p/003.jpg" width="800" height="1200">
    </body></html>"#;
    let cands = mangacore::pipeline::extractor::extract_layer1_static_html(html, &base);
    assert_eq!(
        cands.len(),
        3,
        "must extract CN/JP lazy attributes in Layer 1"
    );
}
