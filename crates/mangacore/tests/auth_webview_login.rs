use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use mangacore::auth_session::{
    AuthSessionStore, ContentPresence, CookieSecurity, DEFAULT_LOGIN_SESSION_TTL_SECS,
    DomainMatchScope, HostAuthSession, LoginDetectionResult, LoginReason, ScopedCookieEntry,
    ScopedCookieJar, cookie_domain_matches, cookie_path_matches, detect_login_requirement,
    is_forbidden_storage_key, is_login_page_url, parse_cookie_header_for_host,
    sanitize_storage_token, with_auth_sessions,
};
use mangacore::http::{HttpClient, HttpPolicy, ProxyConfig, ProxyEndpoint, ProxyProtocol};
use mangacore::url_manga::failure::FetchFailure;
use mangacore::url_manga::{UrlMangaError, UrlMangaNetworkContext, check_access_block};
use mangacore::{ScrapeError, SourceErrorCode, detect_site_structure};
use reqwest::header::REFERER;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

fn future_ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1_900_000_000, |d| {
            d.as_secs() + DEFAULT_LOGIN_SESSION_TTL_SECS
        })
}

fn u(raw: &str) -> Url {
    Url::parse(raw).expect("valid synthetic test url")
}

#[test]
fn detect_login_on_http_401_and_paid_on_402() {
    let target = u("https://reader.example/manga/demo/ch-1");
    let res_401 = detect_login_requirement(
        Some(401),
        None,
        &target,
        &target,
        "<html></html>",
        ContentPresence::Missing,
    );
    assert_eq!(
        res_401,
        LoginDetectionResult::LoginRequired {
            url: target.to_string(),
            reason: LoginReason::Http401,
        }
    );

    let res_402 = detect_login_requirement(
        Some(402),
        None,
        &target,
        &target,
        "<html></html>",
        ContentPresence::Missing,
    );
    assert_eq!(
        res_402,
        LoginDetectionResult::PaidContent {
            url: target.to_string(),
        }
    );
}

#[test]
fn detect_403_captcha_routes_to_challenge_not_login() {
    let target = u("https://reader.example/manga/demo");
    let cf_html = r#"<html><head><title>Just a moment...</title></head><body><div class="cf-turnstile"></div><form id="challenge-form"></form></body></html>"#;
    let res = detect_login_requirement(
        Some(403),
        Some("challenge"),
        &target,
        &target,
        cf_html,
        ContentPresence::Missing,
    );
    assert!(matches!(
        res,
        LoginDetectionResult::CaptchaChallenge {
            status: Some(403),
            ..
        }
    ));
}

#[test]
fn detect_login_redirect_and_ignore_slug_false_positive() {
    let init = u("https://reader.example/manga/chapter-1");
    let redir = u("https://reader.example/login?next=%2Fmanga%2Fchapter-1");
    let res = detect_login_requirement(
        Some(200),
        None,
        &init,
        &redir,
        "<html><body>Sign in</body></html>",
        ContentPresence::Missing,
    );
    assert_eq!(
        res,
        LoginDetectionResult::LoginRequired {
            url: redir.to_string(),
            reason: LoginReason::LoginRedirect,
        }
    );

    let vn_redir = u("https://reader.example/dang-nhap");
    assert!(is_login_page_url(&vn_redir));

    let false_pos_url = u("https://reader.example/manga/solo-login-leveling");
    assert!(!is_login_page_url(&false_pos_url));
    let fp_res = detect_login_requirement(
        Some(200),
        None,
        &false_pos_url,
        &false_pos_url,
        "<html><head><title>Solo Login Leveling</title></head><body><main><p>Synopsis</p></main></body></html>",
        ContentPresence::Missing,
    );
    assert_eq!(fp_res, LoginDetectionResult::None);
}

#[test]
fn detect_password_form_without_content_and_reject_false_positives() {
    let target = u("https://reader.example/manga/demo/ch-1");
    let login_page = r#"<html><body><main><form><input type="email" name="e"><input type="password" name="p"><button>Submit</button></form></main></body></html>"#;
    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            login_page,
            ContentPresence::Missing,
        ),
        LoginDetectionResult::LoginRequired {
            url: target.to_string(),
            reason: LoginReason::PasswordFormWithoutContent,
        }
    );

    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            login_page,
            ContentPresence::Present,
        ),
        LoginDetectionResult::None
    );

    let header_signin_only = r#"
        <html>
          <body>
            <header>
              <a href="/login" class="login-btn">Đăng nhập</a>
              <button>Sign in</button>
              <div class="login-dropdown"><form><input type="password" name="p"></form></div>
            </header>
            <nav><a href="/signin">Đăng nhập để đọc</a></nav>
            <div class="modal auth-modal"><form><input type="password" name="p"></form></div>
            <div style="display: none"><input type="password" name="hidden_p"></div>
            <dialog><input type="password" name="dlg_p"></dialog>
            <main><article><h1>Demo Manga</h1><p>Loading chapters...</p></article></main>
          </body>
        </html>
    "#;
    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            header_signin_only,
            ContentPresence::Missing,
        ),
        LoginDetectionResult::None
    );
}

#[test]
fn detect_login_wall_and_paid_content_markers() {
    let target = u("https://reader.example/manga/demo/ch-5");
    let wall_html = r#"<html><body><main><div class="login-notice">Vui lòng đăng nhập để đọc chương này</div></main></body></html>"#;
    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            wall_html,
            ContentPresence::Missing,
        ),
        LoginDetectionResult::LoginRequired {
            url: target.to_string(),
            reason: LoginReason::LoginWallText,
        }
    );

    let paid_jsonld = r#"<html><head><script type="application/ld+json">{"isAccessibleForFree":false}</script></head><body><main><p>Locked</p></main></body></html>"#;
    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            paid_jsonld,
            ContentPresence::Missing,
        ),
        LoginDetectionResult::PaidContent {
            url: target.to_string(),
        }
    );
    assert!(matches!(
        check_access_block(paid_jsonld, &target),
        Some(UrlMangaError::PaidContent(_))
    ));
}

#[test]
fn scoped_cookie_domain_path_and_https_matching() {
    assert!(cookie_domain_matches(
        "reader.example",
        "reader.example",
        DomainMatchScope::ExactHost
    ));
    assert!(!cookie_domain_matches(
        "img.reader.example",
        "reader.example",
        DomainMatchScope::ExactHost
    ));
    assert!(cookie_domain_matches(
        "img.reader.example",
        "reader.example",
        DomainMatchScope::IncludeSubdomains
    ));
    assert!(!cookie_domain_matches(
        "evil-reader.example",
        "reader.example",
        DomainMatchScope::IncludeSubdomains
    ));
    assert!(!cookie_domain_matches(
        "cdn.other.example",
        "reader.example",
        DomainMatchScope::IncludeSubdomains
    ));
    assert!(!cookie_domain_matches(
        "127.0.0.1",
        "127.0.0.2",
        DomainMatchScope::IncludeSubdomains
    ));

    assert!(cookie_path_matches("/vip/ch1", "/vip"));
    assert!(!cookie_path_matches("/vip2/ch1", "/vip"));
    assert!(cookie_path_matches("/any/path", "/"));

    let jar = ScopedCookieJar::new();
    jar.set_login_cookies(
        "reader.example",
        &[
            ScopedCookieEntry {
                name: "host_sid".to_owned(),
                value: "secret_host".to_owned(),
                domain: "reader.example".to_owned(),
                include_subdomains: false,
                path: "/".to_owned(),
                secure_only: true,
            },
            ScopedCookieEntry {
                name: "sub_sid".to_owned(),
                value: "secret_sub".to_owned(),
                domain: "reader.example".to_owned(),
                include_subdomains: true,
                path: "/".to_owned(),
                secure_only: true,
            },
        ],
    );

    let exact_https = jar.select_cookies_for_url(&u("https://reader.example/ch/1"));
    assert_eq!(exact_https.len(), 2);

    let sub_https = jar.select_cookies_for_url(&u("https://img.reader.example/p1.webp"));
    assert_eq!(
        sub_https,
        vec![("sub_sid".to_owned(), "secret_sub".to_owned())]
    );

    let downgrade_http = jar.select_cookies_for_url(&u("http://reader.example/ch/1"));
    assert_eq!(downgrade_http.len(), 0);

    let third_party = jar.select_cookies_for_url(&u("https://cdn.other.example/p1.webp"));
    assert_eq!(third_party.len(), 0);

    let suffix_spoof = jar.select_cookies_for_url(&u("https://evil-reader.example/p1.webp"));
    assert_eq!(suffix_spoof.len(), 0);
}

#[tokio::test]
async fn cross_domain_redirect_strips_cookie_and_authorization_and_scopes_target_cookie() {
    let listener_a = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind server a");
    let port_a = listener_a.local_addr().expect("addr a").port();

    let listener_b = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind server b");
    let port_b = listener_b.local_addr().expect("addr b").port();

    let server_b = tokio::spawn(async move {
        let (mut socket, _) = listener_b.accept().await.expect("accept b");
        let mut buf = vec![0_u8; 4096];
        let n = socket.read(&mut buf).await.expect("read b");
        let req_text = String::from_utf8_lossy(&buf[..n]).into_owned();
        let resp = "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: 4\r\nConnection: close\r\n\r\nPNG!";
        socket.write_all(resp.as_bytes()).await.expect("write b");
        req_text
    });

    let server_a = tokio::spawn(async move {
        let (mut socket, _) = listener_a.accept().await.expect("accept a");
        let mut buf = vec![0_u8; 4096];
        let n = socket.read(&mut buf).await.expect("read a");
        let req_text = String::from_utf8_lossy(&buf[..n]).into_owned();
        let resp = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://localhost:{port_b}/img/1.png\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        socket.write_all(resp.as_bytes()).await.expect("write a");
        req_text
    });

    let jar = Arc::new(ScopedCookieJar::new());
    jar.set_login_cookies(
        "127.0.0.1",
        &parse_cookie_header_for_host(
            "127.0.0.1",
            "origin_sid=alpha123",
            DomainMatchScope::ExactHost,
            CookieSecurity::AnyScheme,
        ),
    );
    jar.set_login_cookies(
        "localhost",
        &parse_cookie_header_for_host(
            "localhost",
            "cdn_sid=beta456",
            DomainMatchScope::ExactHost,
            CookieSecurity::AnyScheme,
        ),
    );

    let net = UrlMangaNetworkContext {
        vpn_active: false,
        system_proxy_url: None,
        cookie_jar: Some(Arc::clone(&jar)),
        user_agent: Some("RtMagaTestWebView/1.0".to_owned()),
    };
    let client = mangacore::url_manga::build_http_client_with_context(
        &mangacore::doh::DohConfig::default(),
        &mangacore::http::ProxyConfig::default(),
        &net,
    )
    .expect("build client");

    let resp = client
        .get(format!("http://127.0.0.1:{port_a}/img/1.png"))
        .header(REFERER, format!("http://127.0.0.1:{port_a}/chapter/1"))
        .header(
            reqwest::header::AUTHORIZATION,
            "Bearer super_secret_jwt_token_12345",
        )
        .send()
        .await
        .expect("redirect fetch");
    assert_eq!(resp.status().as_u16(), 200);
    let body = resp.bytes().await.expect("body");
    assert_eq!(&body[..], b"PNG!");

    let req_a = server_a.await.expect("join a");
    let req_b = server_b.await.expect("join b");

    assert!(
        req_a.contains("origin_sid=alpha123"),
        "origin should receive its own cookie"
    );
    assert!(
        req_a.contains("RtMagaTestWebView/1.0"),
        "origin should receive WebView UA"
    );
    assert!(
        !req_b.contains("origin_sid=alpha123"),
        "redirect target must never receive origin cookie"
    );
    assert!(
        !req_b.contains("super_secret_jwt_token_12345"),
        "redirect target must never receive origin Authorization"
    );
    assert!(
        req_b.contains("cdn_sid=beta456"),
        "redirect target receives only its own scoped cookie"
    );
    assert!(
        req_b.to_ascii_lowercase().contains("referer:"),
        "image fetch preserves Referer"
    );
}

#[test]
fn debug_redacts_secrets_and_logout_clears_only_target_domain() {
    let entry = ScopedCookieEntry {
        name: "session".to_owned(),
        value: "very_secret_cookie_value_999".to_owned(),
        domain: "site-a.example".to_owned(),
        include_subdomains: false,
        path: "/".to_owned(),
        secure_only: true,
    };
    let session = HostAuthSession {
        domain: "site-a.example".to_owned(),
        user_agent: "Mozilla/5.0 WebViewTest".to_owned(),
        cookies: vec![entry.clone()],
        auth_token: Some("eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.secretpayload.sig".to_owned()),
        updated_at: 1_750_000_000,
        expires_at: future_ts(),
    };

    let dbg_entry = format!("{entry:?}");
    let dbg_session = format!("{session:?}");
    assert!(!dbg_entry.contains("very_secret_cookie_value_999"));
    assert!(!dbg_session.contains("very_secret_cookie_value_999"));
    assert!(!dbg_session.contains("secretpayload"));

    let http = HttpClient::with_policy(HttpPolicy::default()).expect("http client");
    http.set_login_session(session);
    http.set_login_session(HostAuthSession {
        domain: "site-b.example".to_owned(),
        user_agent: "Mozilla/5.0 WebViewTest".to_owned(),
        cookies: parse_cookie_header_for_host(
            "site-b.example",
            "b_sid=keep_me",
            DomainMatchScope::ExactHost,
            CookieSecurity::HttpsOnly,
        ),
        auth_token: None,
        updated_at: 1_750_000_001,
        expires_at: future_ts(),
    });
    http.add_cookie("runtime_tok=xyz; Path=/", &u("https://site-a.example/"));

    assert!(
        http.cookie_header_for(&u("https://site-a.example/"))
            .is_some()
    );
    assert!(
        http.cookie_header_for(&u("https://site-b.example/"))
            .is_some()
    );

    http.clear_login_session("site-a.example");
    assert!(
        http.cookie_header_for(&u("https://site-a.example/"))
            .is_none()
    );
    assert!(!http.has_active_login_session_for(&u("https://site-a.example/")));
    assert!(
        http.cookie_header_for(&u("https://site-b.example/"))
            .is_some()
    );

    http.clear_all_login_sessions();
    assert!(
        http.cookie_header_for(&u("https://site-b.example/"))
            .is_none()
    );
    assert_eq!(http.login_sessions_summary().len(), 0);
}

#[tokio::test]
async fn token_sanitization_and_task_local_bearer_scoping() {
    assert!(is_forbidden_storage_key("user_password"));
    assert!(is_forbidden_storage_key("loginPwd"));
    assert!(!is_forbidden_storage_key("access_token"));

    assert_eq!(
        sanitize_storage_token(Some("  \"Bearer abcdefghijklmnopqrstuvwxyz1234\"  ")),
        Some("abcdefghijklmnopqrstuvwxyz1234".to_owned())
    );
    assert_eq!(sanitize_storage_token(Some("short")), None);
    assert_eq!(
        sanitize_storage_token(Some("bad\r\ninjected_header_token_123456")),
        None
    );

    let store = Arc::new(AuthSessionStore::new());
    store.upsert(HostAuthSession {
        domain: "api-site.example".to_owned(),
        user_agent: "WebViewUA/99".to_owned(),
        cookies: Vec::new(),
        auth_token: Some("eyJhbGciOiJIUzI1NiJ9.valid_token_body_123456".to_owned()),
        updated_at: 1_750_000_000,
        expires_at: future_ts(),
    });

    with_auth_sessions(Arc::clone(&store), async {
        assert!(
            mangacore::auth_session::current_task_bearer_token(&u(
                "https://api-site.example/manga/1"
            ))
            .is_some()
        );
        assert!(
            mangacore::auth_session::current_task_bearer_token(&u(
                "https://api.api-site.example/v1/chapters"
            ))
            .is_some()
        );
        assert!(
            mangacore::auth_session::current_task_bearer_token(&u(
                "http://api-site.example/manga/1"
            ))
            .is_none()
        );
        assert!(
            mangacore::auth_session::current_task_bearer_token(&u(
                "https://cdn.other.example/img.jpg"
            ))
            .is_none()
        );
    })
    .await;

    let failure = FetchFailure::LoginRequired {
        url: "https://api-site.example/ch/1".to_owned(),
        host: "api-site.example".to_owned(),
        expired: true,
    };
    let encoded = failure.encode_envelope();
    assert_eq!(FetchFailure::decode_envelope(&encoded), Some(failure));
}

#[test]
fn detect_password_form_and_wall_text_inside_tailwind_overflow_hidden_and_plain_p() {
    let target = u("https://reader.example/manga/demo/ch-1");
    let tailwind_form = r#"
        <html>
          <body class="overflow-x-hidden bg-slate-950 has-navbar">
            <main class="overflow-hidden">
              <div class="rounded-xl overflow-hidden shadow">
                <form><input type="text" name="user"><input type="password" name="pw"></form>
              </div>
            </main>
          </body>
        </html>
    "#;
    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            tailwind_form,
            ContentPresence::Missing,
        ),
        LoginDetectionResult::LoginRequired {
            url: target.to_string(),
            reason: LoginReason::PasswordFormWithoutContent,
        }
    );

    let plain_p_wall = r#"
        <html>
          <body class="overflow-hidden">
            <main>
              <div class="p-6 text-center">
                <p>Vui lòng đăng nhập để đọc chương này</p>
              </div>
            </main>
          </body>
        </html>
    "#;
    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            plain_p_wall,
            ContentPresence::Missing,
        ),
        LoginDetectionResult::LoginRequired {
            url: target.to_string(),
            reason: LoginReason::LoginWallText,
        }
    );

    let tailwind_benign = r#"
        <html>
          <body class="overflow-x-hidden">
            <header><a href="/login">Đăng nhập</a></header>
            <main><p>Demo synopsis text without login wall.</p></main>
          </body>
        </html>
    "#;
    assert_eq!(
        detect_login_requirement(
            Some(200),
            None,
            &target,
            &target,
            tailwind_benign,
            ContentPresence::Missing,
        ),
        LoginDetectionResult::None
    );
}

#[test]
fn detect_login_url_with_extensions_and_spa_hash_routes() {
    for raw in [
        "https://reader.example/login.php",
        "https://reader.example/dang-nhap.html",
        "https://reader.example/member/sign-in.php?next=/ch/1",
        "https://reader.example/#/login",
        "https://reader.example/#/auth/signin",
    ] {
        assert!(
            is_login_page_url(&u(raw)),
            "expected login page URL to be detected: {raw}"
        );
    }

    for benign in [
        "https://reader.example/manga/solo-login-leveling.html",
        "https://reader.example/#/manga/login-hero",
    ] {
        assert!(
            !is_login_page_url(&u(benign)),
            "slug containing login must not false-positive: {benign}"
        );
    }
}

#[test]
fn chapter_page_with_dropdown_and_login_wall_without_images_detects_login() {
    let chapter_url = u("https://reader.example/manga/demo/chapter-5");
    let gated_chapter_html = r#"
        <html>
          <body class="overflow-x-hidden">
            <select id="chapter-select">
              <option value="/manga/demo/chapter-1">Chapter 1</option>
              <option value="/manga/demo/chapter-5" selected>Chapter 5</option>
            </select>
            <main>
              <div class="p-4">
                <p>Please log in to view this chapter.</p>
              </div>
            </main>
          </body>
        </html>
    "#;
    assert!(
        matches!(
            check_access_block(gated_chapter_html, &chapter_url),
            Some(UrlMangaError::LoginRequired(_))
        ),
        "chapter page with zero images and a chapter dropdown must still detect login wall"
    );
}

#[tokio::test]
async fn detect_site_structure_surfaces_login_required_instead_of_swallowing() {
    let listener_401 = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind 401 server");
    let port_401 = listener_401.local_addr().expect("addr 401").port();
    let srv_401 = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener_401.accept().await {
            let mut buf = [0_u8; 2048];
            let _ = sock.read(&mut buf).await;
            let resp = "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/html\r\nContent-Length: 12\r\nConnection: close\r\n\r\nUnauthorized";
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let listener_form = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind form server");
    let port_form = listener_form.local_addr().expect("addr form").port();
    let srv_form = tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener_form.accept().await {
            let mut buf = [0_u8; 2048];
            let _ = sock.read(&mut buf).await;
            let body = r#"<html><body class="overflow-x-hidden"><main><form><input type="email" name="u"><input type="password" name="p"></form></main></body></html>"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    let client_401 = HttpClient::with_policy(HttpPolicy {
        proxy: ProxyConfig {
            enabled: true,
            default_proxy: ProxyEndpoint {
                protocol: ProxyProtocol::Http,
                host: "127.0.0.1".to_owned(),
                port: port_401,
                username: None,
                password: None,
            },
            allow_direct_fallback: false,
            ..ProxyConfig::default()
        },
        ..HttpPolicy::default()
    })
    .expect("valid proxy client 401");

    let err_401 = detect_site_structure(&client_401, "http://gated-401.example/")
        .await
        .expect_err("HTTP 401 source must surface LoginRequired instead of Unreachable");
    srv_401.abort();
    assert!(
        matches!(
            err_401,
            ScrapeError::Classified(ref d) if d.code == SourceErrorCode::LoginRequired
        ),
        "expected Classified(LoginRequired) for 401 source, got {err_401:?}"
    );

    let client_form = HttpClient::with_policy(HttpPolicy {
        proxy: ProxyConfig {
            enabled: true,
            default_proxy: ProxyEndpoint {
                protocol: ProxyProtocol::Http,
                host: "127.0.0.1".to_owned(),
                port: port_form,
                username: None,
                password: None,
            },
            allow_direct_fallback: false,
            ..ProxyConfig::default()
        },
        ..HttpPolicy::default()
    })
    .expect("valid proxy client form");

    let err_form = detect_site_structure(&client_form, "http://gated-form.example/")
        .await
        .expect_err("login-form source must surface LoginRequired instead of silent BrowserOnly");
    srv_form.abort();
    assert!(
        matches!(
            err_form,
            ScrapeError::Classified(ref d) if d.code == SourceErrorCode::LoginRequired
        ),
        "expected Classified(LoginRequired) for login-form source, got {err_form:?}"
    );
}
