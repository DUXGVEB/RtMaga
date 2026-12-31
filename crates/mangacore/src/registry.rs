use std::sync::Arc;

use url::Url;

use crate::catalog::parser::{
    is_degenerate_catalog_entries, parse_catalog_doc, parse_catalog_from_json_payloads_doc,
    try_rest_manga_v5_catalog_fallback,
};
use crate::cms::{
    CmsKind, detect_cms_from_html, normalize_source_root, parse_cms_catalog_doc,
    try_follow_landing_page_catalog,
};
use crate::error::ScrapeError;
use crate::http::{HttpClient, RequestPriority, normalize_url};
use crate::model::CatalogPage;
use crate::profile::{InMemoryProfileStore, ProfileStore};
use crate::recognize::UrlKind;
use crate::tier3::{
    CapturedXhrJson, InteractiveSessionMode, NoopTier3Backend, NullPageSink, Tier3BrowserBackend,
    Tier3Mode, Tier3Request,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum HeadlessPolicy {
    #[default]
    Enabled,
    Disabled,
}

#[derive(Debug, Clone)]
pub struct Registry {
    http: HttpClient,
    profiles: Arc<dyn ProfileStore>,
    tier3: Arc<dyn Tier3BrowserBackend>,
}

impl Registry {
    pub fn new() -> Result<Self, ScrapeError> {
        let http = HttpClient::new()?;
        Ok(Self::with_http(http))
    }

    #[must_use]
    pub fn with_http(http: HttpClient) -> Self {
        let profiles: Arc<dyn ProfileStore> = Arc::new(InMemoryProfileStore::new());
        let tier3 = default_tier3_backend();
        Self::with_adaptive(http, profiles, tier3)
    }

    #[must_use]
    pub fn with_adaptive(
        http: HttpClient,
        profiles: Arc<dyn ProfileStore>,
        tier3: Arc<dyn Tier3BrowserBackend>,
    ) -> Self {
        Self {
            http,
            profiles,
            tier3,
        }
    }

    #[must_use]
    pub fn http(&self) -> &HttpClient {
        &self.http
    }

    #[must_use]
    pub fn profiles(&self) -> &Arc<dyn ProfileStore> {
        &self.profiles
    }

    pub async fn resolve_catalog(
        &self,
        raw_url: &str,
        headless_policy: HeadlessPolicy,
        priority: RequestPriority,
    ) -> Result<CatalogPage, ScrapeError> {
        let parsed = normalize_url(raw_url)?;
        let http = self.http.with_default_priority(priority);
        match http.fetch_html(&parsed).await {
            Ok(page) => {
                let parsed_direct = {
                    let doc = scraper::Html::parse_document(&page.html);
                    let root = normalize_source_root(page.final_url.as_str())
                        .unwrap_or_else(|_| page.final_url.clone());
                    let cms_cat = detect_cms_from_html(&doc, &page.html).and_then(|cms_kind| {
                        parse_cms_catalog_doc(cms_kind, &doc, &page.final_url, &root, None, 1)
                    });
                    cms_cat.or_else(|| {
                        parse_catalog_doc(&doc, &page.html, &page.final_url, UrlKind::CatalogPage)
                            .ok()
                    })
                };
                if let Some(cat) = parsed_direct {
                    return Ok(cat);
                }
                if let Ok(root) = normalize_source_root(page.final_url.as_str())
                    && let Some((landing_cat, _)) = try_follow_landing_page_catalog(
                        &http,
                        &page,
                        &root,
                        CmsKind::UniversalHeuristic,
                        None,
                        1,
                    )
                    .await
                {
                    return Ok(landing_cat);
                }
                if let Some(gate_err) = self.classify_gate_error(
                    Some(page.status),
                    &parsed,
                    &page.final_url,
                    &page.html,
                ) {
                    return Err(gate_err);
                }
                if let Some(api_cat) =
                    try_rest_manga_v5_catalog_fallback(&http, &page.final_url, None, None, 1).await
                {
                    return Ok(api_cat);
                }
                if headless_policy == HeadlessPolicy::Enabled && self.tier3.is_available() {
                    return self
                        .resolve_catalog_tier3_url(&page.final_url, UrlKind::CatalogPage)
                        .await;
                }
                Err(ScrapeError::NotRecognized {
                    url: page.final_url,
                    reason: "page did not match a catalog listing",
                })
            }
            Err(err) => {
                if matches!(
                    &err,
                    ScrapeError::Classified(detail)
                        if matches!(
                            detail.code,
                            crate::diagnostics::SourceErrorCode::LoginRequired
                                | crate::diagnostics::SourceErrorCode::SessionExpired
                                | crate::diagnostics::SourceErrorCode::PaywallOrSubscriptionRequired
                        )
                ) {
                    return Err(err);
                }
                if headless_policy == HeadlessPolicy::Enabled && self.tier3.is_available() {
                    return self
                        .resolve_catalog_tier3_url(&parsed, UrlKind::CatalogPage)
                        .await;
                }
                Err(err)
            }
        }
    }

    fn classify_gate_error(
        &self,
        status: Option<u16>,
        initial_url: &Url,
        final_url: &Url,
        html: &str,
    ) -> Option<ScrapeError> {
        let host = final_url.host_str().unwrap_or("unknown").to_owned();
        match crate::auth_session::detect_login_requirement(
            status,
            None,
            initial_url,
            final_url,
            html,
            crate::auth_session::ContentPresence::Missing,
        ) {
            crate::auth_session::LoginDetectionResult::LoginRequired { url, .. } => {
                let code = if self.http.has_active_login_session_for(final_url) {
                    crate::diagnostics::SourceErrorCode::SessionExpired
                } else {
                    crate::diagnostics::SourceErrorCode::LoginRequired
                };
                Some(ScrapeError::classified(
                    crate::error::ClassifiedFailureDetail {
                        code,
                        url,
                        host: Some(host),
                        status,
                        stage: "catalog_access_gate".to_owned(),
                        detail: "login required to access source catalog".to_owned(),
                        evidence: vec!["login_gate_detected".to_owned()],
                    },
                ))
            }
            crate::auth_session::LoginDetectionResult::PaidContent { url } => Some(
                ScrapeError::classified(crate::error::ClassifiedFailureDetail {
                    code: crate::diagnostics::SourceErrorCode::PaywallOrSubscriptionRequired,
                    url,
                    host: Some(host),
                    status,
                    stage: "catalog_access_gate".to_owned(),
                    detail: "paid subscription required to access source content".to_owned(),
                    evidence: vec!["paywall_detected".to_owned()],
                }),
            ),
            crate::auth_session::LoginDetectionResult::CaptchaChallenge { .. } => {
                Some(ScrapeError::Blocked {
                    host,
                    url: final_url.clone(),
                })
            }
            crate::auth_session::LoginDetectionResult::None => None,
        }
    }

    pub async fn resolve_catalog_tier3_url(
        &self,
        url: &Url,
        url_kind: UrlKind,
    ) -> Result<CatalogPage, ScrapeError> {
        if !self.tier3.is_available() {
            return Err(ScrapeError::Headless(
                "Tier 3 browser backend is unavailable".to_owned(),
            ));
        }
        let req = Tier3Request::new(url.clone(), Tier3Mode::XhrOrDom);
        let out = self
            .tier3
            .extract(
                req,
                &self.http,
                Arc::new(NullPageSink),
                crate::http::CancellationToken::new(),
            )
            .await?;
        if crate::http::looks_like_challenge_html(&out.rendered_html) {
            let host = out.final_url.host_str().unwrap_or("unknown").to_owned();
            return Err(ScrapeError::Blocked {
                host,
                url: out.final_url,
            });
        }
        let PartitionedTier3Xhr {
            payloads: xhr_payloads,
            gate: xhr_gate,
        } = partition_tier3_xhr_payloads(out.captured_xhr, &out.final_url);
        let xhr_count = xhr_payloads.len();
        let (dom_cat, xhr_cat) = {
            let doc = scraper::Html::parse_document(&out.rendered_html);
            let root = normalize_source_root(out.final_url.as_str())
                .unwrap_or_else(|_| out.final_url.clone());
            let cms_cat = detect_cms_from_html(&doc, &out.rendered_html).and_then(|cms_kind| {
                parse_cms_catalog_doc(cms_kind, &doc, &out.final_url, &root, None, 1)
            });
            let d_cat = cms_cat
                .or_else(|| {
                    parse_catalog_doc(&doc, &out.rendered_html, &out.final_url, url_kind).ok()
                })
                .filter(|c| !is_degenerate_catalog_entries(&c.entries));
            let x_cat = if xhr_payloads.is_empty() {
                None
            } else {
                parse_catalog_from_json_payloads_doc(&xhr_payloads, &out.final_url, &doc, url_kind)
                    .ok()
            };
            (d_cat, x_cat)
        };
        tracing::info!(
            html_len = out.rendered_html.len(),
            xhr_count,
            dom_entries = dom_cat.as_ref().map_or(0, |c| c.entries.len()),
            xhr_entries = xhr_cat.as_ref().map_or(0, |c| c.entries.len()),
            "tier3 catalog resolve summary"
        );
        match (dom_cat, xhr_cat) {
            (Some(dom), Some(xhr)) => {
                let dom_unique = unique_catalog_title_count(&dom);
                let xhr_unique = unique_catalog_title_count(&xhr);
                let dom_covers = dom.entries.iter().filter(|e| e.cover.is_some()).count();
                let xhr_covers = xhr.entries.iter().filter(|e| e.cover.is_some()).count();
                if xhr_unique > dom_unique || (xhr_unique == dom_unique && xhr_covers >= dom_covers)
                {
                    return Ok(xhr);
                }
                return Ok(dom);
            }
            (Some(dom), None) => return Ok(dom),
            (None, Some(xhr)) => return Ok(xhr),
            (None, None) => {
                if let Some(api_cat) =
                    try_rest_manga_v5_catalog_fallback(&self.http, &out.final_url, None, None, 1)
                        .await
                {
                    return Ok(api_cat);
                }
            }
        }
        if let Some(gate_err) =
            self.classify_gate_error(None, url, &out.final_url, &out.rendered_html)
        {
            return Err(gate_err);
        }
        if let Some((status, gate_url)) = xhr_gate
            && let Some(gate_err) = self.classify_gate_error(Some(status), url, &gate_url, "")
        {
            return Err(gate_err);
        }
        Err(ScrapeError::NotRecognized {
            url: out.final_url,
            reason: "rendered page did not match a catalog listing",
        })
    }

    pub async fn fetch_tier3_html(&self, url: &Url) -> Result<(String, Url), ScrapeError> {
        if !self.tier3.is_available() {
            return Err(ScrapeError::Headless(
                "Tier 3 browser backend is unavailable".to_owned(),
            ));
        }
        let req = Tier3Request::new(url.clone(), Tier3Mode::XhrOrDom);
        let out = self
            .tier3
            .extract(
                req,
                &self.http,
                Arc::new(NullPageSink),
                crate::http::CancellationToken::new(),
            )
            .await?;
        if crate::http::looks_like_challenge_html(&out.rendered_html) {
            let host = out.final_url.host_str().unwrap_or("unknown").to_owned();
            return Err(ScrapeError::Blocked {
                host,
                url: out.final_url,
            });
        }
        Ok((out.rendered_html, out.final_url))
    }

    pub async fn open_manual_verification(&self, url: &Url) -> Result<(), ScrapeError> {
        self.tier3
            .open_interactive(url, InteractiveSessionMode::ManualVerification, &self.http)
            .await
    }

    pub async fn shutdown_tier3(&self) {
        self.tier3.shutdown().await;
    }
}

fn unique_catalog_title_count(cat: &CatalogPage) -> usize {
    let mut unique = std::collections::HashSet::new();
    for entry in &cat.entries {
        if !crate::parse::dom::is_placeholder_card_title(&entry.title) {
            unique.insert(entry.title.trim().to_lowercase());
        }
    }
    unique.len()
}

struct PartitionedTier3Xhr {
    payloads: Vec<(Url, String)>,
    gate: Option<(u16, Url)>,
}

fn partition_tier3_xhr_payloads(
    captured_xhr: Vec<CapturedXhrJson>,
    final_url: &Url,
) -> PartitionedTier3Xhr {
    let target_domain = final_url
        .host_str()
        .map(crate::auth_session::normalize_auth_domain)
        .unwrap_or_default();
    let mut gate: Option<(u16, Url)> = None;
    let mut payloads: Vec<(Url, String)> = Vec::new();
    for x in captured_xhr {
        let same_domain = !target_domain.is_empty()
            && x.url
                .host_str()
                .map(crate::auth_session::normalize_auth_domain)
                .is_some_and(|d| d == target_domain);
        if same_domain {
            if x.status == 401 && !matches!(gate, Some((401, _))) {
                gate = Some((401, x.url.clone()));
            } else if x.status == 402 && gate.is_none() {
                gate = Some((402, x.url.clone()));
            }
        }
        if x.status < 400 && !x.body.trim().is_empty() {
            payloads.push((x.url, x.body));
        }
    }
    PartitionedTier3Xhr { payloads, gate }
}

#[must_use]
pub fn default_tier3_backend() -> Arc<dyn Tier3BrowserBackend> {
    Arc::new(NoopTier3Backend)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_tier3_xhr_detects_same_domain_401_and_ignores_third_party_401() {
        let page_url = Url::parse("https://reader.example/catalog").expect("valid page url");
        let third_party = CapturedXhrJson {
            url: Url::parse("https://analytics.other.example/track").expect("valid 3p url"),
            method: "GET".to_owned(),
            status: 401,
            headers: std::collections::BTreeMap::new(),
            body: "{}".to_owned(),
        };
        let same_api = CapturedXhrJson {
            url: Url::parse("https://api.reader.example/v1/series").expect("valid api url"),
            method: "GET".to_owned(),
            status: 401,
            headers: std::collections::BTreeMap::new(),
            body: r#"{"error":"unauthorized"}"#.to_owned(),
        };
        let ok_payload = CapturedXhrJson {
            url: Url::parse("https://api.reader.example/v1/meta").expect("valid ok url"),
            method: "GET".to_owned(),
            status: 200,
            headers: std::collections::BTreeMap::new(),
            body: r#"{"ok":true}"#.to_owned(),
        };

        let only_3p = partition_tier3_xhr_payloads(vec![third_party.clone()], &page_url);
        assert_eq!(only_3p.payloads.len(), 0);
        assert!(only_3p.gate.is_none());

        let parsed =
            partition_tier3_xhr_payloads(vec![third_party, same_api, ok_payload], &page_url);
        assert_eq!(parsed.payloads.len(), 1);
        assert_eq!(
            parsed.gate.map(|(s, u)| (s, u.to_string())),
            Some((401, "https://api.reader.example/v1/series".to_owned()))
        );
    }
}
