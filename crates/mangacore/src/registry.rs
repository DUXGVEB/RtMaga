use std::sync::Arc;

use url::Url;

use crate::catalog::parser::parse_catalog_html;
use crate::error::ScrapeError;
use crate::http::{HttpClient, RequestPriority, normalize_url};
use crate::model::CatalogPage;
use crate::profile::{InMemoryProfileStore, ProfileStore};
use crate::recognize::UrlKind;
use crate::tier3::{
    InteractiveSessionMode, NoopTier3Backend, NullPageSink, Tier3BrowserBackend, Tier3Mode,
    Tier3Request,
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
                if let Ok(cat) =
                    parse_catalog_html(&page.html, &page.final_url, UrlKind::CatalogPage)
                {
                    return Ok(cat);
                }
                if headless_policy == HeadlessPolicy::Enabled && self.tier3.is_available() {
                    return self.resolve_catalog_tier3(&page.final_url).await;
                }
                Err(ScrapeError::NotRecognized {
                    url: page.final_url,
                    reason: "page did not match a catalog listing",
                })
            }
            Err(err) => {
                if headless_policy == HeadlessPolicy::Enabled && self.tier3.is_available() {
                    return self.resolve_catalog_tier3(&parsed).await;
                }
                Err(err)
            }
        }
    }

    async fn resolve_catalog_tier3(&self, url: &Url) -> Result<CatalogPage, ScrapeError> {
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
        parse_catalog_html(&out.rendered_html, &out.final_url, UrlKind::CatalogPage)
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

#[must_use]
pub fn default_tier3_backend() -> Arc<dyn Tier3BrowserBackend> {
    Arc::new(NoopTier3Backend)
}
