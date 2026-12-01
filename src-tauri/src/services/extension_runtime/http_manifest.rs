//! Pure-Rust SSRF-safe HTTP JSON manifest runtime adapter.
//!
//! Supports HTTP addon manifest endpoints (`catalog`, `meta`, `stream`), templated declarative JSON
//! endpoint definitions (`endpoints: { catalog, search, details, chapters, pages }`), and inline
//! declarative definitions without executing untrusted native or script code.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use url::Url;

use crate::repo::diagnostics::redact_sensitive;
use crate::services::extension_runtime::provider::{
    ExtensionCatalogPage, ExtensionChapterEntry, ExtensionMangaDetails, ExtensionPageItem,
    SandboxedHttpMethod, SandboxedHttpRequest, SandboxedHttpTransport, SourceProvider, json_str,
    normalize_catalog_page, normalize_chapters, normalize_manga_details, normalize_pages,
};
use crate::services::extensions::{ExtensionError, RUNTIME_DECLARATIVE_JSON};

/// Sandboxed HTTP JSON manifest [`SourceProvider`] implementation.
#[derive(Debug)]
pub(crate) struct HttpManifestProvider {
    manifest: serde_json::Value,
    base_url: Option<Url>,
    default_type: String,
    default_catalog_id: String,
    transport: Arc<dyn SandboxedHttpTransport>,
}

impl HttpManifestProvider {
    /// Builds an [`HttpManifestProvider`] from persisted canonical `manifest_json` and optional
    /// originating `source_url`.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] if `manifest_json` is not a valid JSON
    /// object.
    pub(crate) fn from_manifest_json(
        manifest_json: &str,
        source_url: Option<&str>,
        transport: Arc<dyn SandboxedHttpTransport>,
    ) -> Result<Self, ExtensionError> {
        let manifest: serde_json::Value = serde_json::from_str(manifest_json).map_err(|_| {
            ExtensionError::invalid(
                "Extension manifest metadata is corrupted.",
                Some("invalid JSON".to_owned()),
            )
        })?;
        let obj = manifest.as_object().ok_or_else(|| {
            ExtensionError::invalid("Extension manifest must be a JSON object.", None)
        })?;

        let base_url = derive_base_url(obj, source_url);
        let (default_type, default_catalog_id) = derive_primary_catalog(obj);

        Ok(Self {
            manifest,
            base_url,
            default_type,
            default_catalog_id,
            transport,
        })
    }

    fn endpoint_template(&self, key: &str) -> Option<String> {
        self.manifest
            .get("endpoints")
            .and_then(serde_json::Value::as_object)
            .and_then(|map| json_str(map, &[key]))
    }

    fn build_request_url(&self, template_or_path: &str) -> Result<String, ExtensionError> {
        let trimmed = template_or_path.trim();
        if let Ok(parsed) = Url::parse(trimmed)
            && matches!(parsed.scheme(), "http" | "https")
        {
            return Ok(parsed.to_string());
        }
        let base = self.base_url.as_ref().ok_or_else(|| {
            ExtensionError::invalid(
                "Extension manifest does not specify a valid HTTP base URL.",
                None,
            )
        })?;
        let joined = base.join(trimmed.trim_start_matches('/')).map_err(|_| {
            ExtensionError::invalid("Extension endpoint URL could not be resolved.", None)
        })?;
        if !matches!(joined.scheme(), "http" | "https") {
            return Err(ExtensionError::invalid(
                "Extension endpoint must use HTTP or HTTPS.",
                None,
            ));
        }
        Ok(joined.to_string())
    }

    async fn fetch_json(&self, url: String) -> Result<serde_json::Value, ExtensionError> {
        let resp = self
            .transport
            .send(SandboxedHttpRequest {
                method: SandboxedHttpMethod::Get,
                url,
                headers: BTreeMap::new(),
                body: None,
            })
            .await?;
        if !(200..300).contains(&resp.status) {
            return Err(ExtensionError::Network {
                message: format!("Extension endpoint returned HTTP {}.", resp.status),
            });
        }
        tracing::debug!(
            target: "extension_http",
            final_url = %redact_sensitive(&resp.final_url),
            bytes = resp.body.len(),
            "fetched extension manifest JSON response"
        );
        serde_json::from_slice(&resp.body).map_err(|e| {
            ExtensionError::invalid(
                "Extension endpoint returned malformed JSON.",
                Some(redact_sensitive(&e.to_string())),
            )
        })
    }
}

#[async_trait]
impl SourceProvider for HttpManifestProvider {
    fn runtime_kind(&self) -> &'static str {
        RUNTIME_DECLARATIVE_JSON
    }

    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        if let Some(inline) = self
            .manifest
            .get("catalog")
            .or_else(|| self.manifest.get("items"))
            .filter(|v| v.is_array() || v.is_object())
        {
            return normalize_catalog_page(inline, safe_page, self.base_url.as_ref());
        }

        let path = if let Some(tpl) = self.endpoint_template("catalog") {
            tpl.replace("{page}", &safe_page.to_string())
        } else if safe_page > 1 {
            let skip = safe_page.saturating_sub(1).saturating_mul(20);
            format!(
                "catalog/{}/{}/skip={skip}.json",
                percent_encode_segment(&self.default_type),
                percent_encode_segment(&self.default_catalog_id),
            )
        } else {
            format!(
                "catalog/{}/{}.json",
                percent_encode_segment(&self.default_type),
                percent_encode_segment(&self.default_catalog_id),
            )
        };

        let url = self.build_request_url(&path)?;
        let value = self.fetch_json(url).await?;
        normalize_catalog_page(&value, safe_page, self.base_url.as_ref())
    }

    async fn search(&self, query: &str, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let clean_query = query.trim();
        if clean_query.is_empty() {
            return self.catalog(safe_page).await;
        }

        if let Some(inline) = self
            .manifest
            .get("catalog")
            .or_else(|| self.manifest.get("items"))
            .filter(|v| v.is_array() || v.is_object())
        {
            let mut full = normalize_catalog_page(inline, safe_page, self.base_url.as_ref())?;
            let needle = clean_query.to_ascii_lowercase();
            full.items
                .retain(|item| item.title.to_ascii_lowercase().contains(&needle));
            return Ok(full);
        }

        let encoded = percent_encode_segment(clean_query);
        let path = if let Some(tpl) = self.endpoint_template("search") {
            tpl.replace("{query}", &encoded)
                .replace("{page}", &safe_page.to_string())
        } else {
            format!(
                "catalog/{}/{}/search={encoded}.json",
                percent_encode_segment(&self.default_type),
                percent_encode_segment(&self.default_catalog_id),
            )
        };

        let url = self.build_request_url(&path)?;
        let value = self.fetch_json(url).await?;
        normalize_catalog_page(&value, safe_page, self.base_url.as_ref())
    }

    async fn manga_details(
        &self,
        manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError> {
        let id = manga_id_or_url.trim();
        if id.is_empty() {
            return Err(ExtensionError::invalid(
                "Missing title identifier for extension query.",
                None,
            ));
        }

        if let Some(inline) = self
            .manifest
            .get("details")
            .and_then(serde_json::Value::as_object)
            .and_then(|map| map.get(id))
        {
            return normalize_manga_details(inline, id, self.base_url.as_ref());
        }

        let encoded = percent_encode_segment(id);
        let path = if let Some(tpl) = self.endpoint_template("details") {
            tpl.replace("{id}", &encoded)
        } else {
            format!(
                "meta/{}/{encoded}.json",
                percent_encode_segment(&self.default_type),
            )
        };

        let url = self.build_request_url(&path)?;
        let value = self.fetch_json(url).await?;
        normalize_manga_details(&value, id, self.base_url.as_ref())
    }

    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
        let id = manga_id_or_url.trim();
        if id.is_empty() {
            return Err(ExtensionError::invalid(
                "Missing title identifier for extension chapter query.",
                None,
            ));
        }

        if let Some(inline) = self
            .manifest
            .get("chapters")
            .and_then(serde_json::Value::as_object)
            .and_then(|map| map.get(id))
        {
            return normalize_chapters(inline, self.base_url.as_ref());
        }

        let encoded = percent_encode_segment(id);
        let path = if let Some(tpl) = self
            .endpoint_template("chapters")
            .or_else(|| self.endpoint_template("details"))
        {
            tpl.replace("{id}", &encoded)
        } else {
            format!(
                "meta/{}/{encoded}.json",
                percent_encode_segment(&self.default_type),
            )
        };

        let url = self.build_request_url(&path)?;
        let value = self.fetch_json(url).await?;
        normalize_chapters(&value, self.base_url.as_ref())
    }

    async fn pages(
        &self,
        chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
        let id = chapter_id_or_url.trim();
        if id.is_empty() {
            return Err(ExtensionError::invalid(
                "Missing chapter identifier for extension page query.",
                None,
            ));
        }

        if let Some(inline) = self
            .manifest
            .get("pages")
            .and_then(serde_json::Value::as_object)
            .and_then(|map| map.get(id))
        {
            return normalize_pages(inline, self.base_url.as_ref());
        }

        let encoded = percent_encode_segment(id);
        let path = if let Some(tpl) = self.endpoint_template("pages") {
            tpl.replace("{id}", &encoded)
        } else {
            format!(
                "stream/{}/{encoded}.json",
                percent_encode_segment(&self.default_type),
            )
        };

        let url = self.build_request_url(&path)?;
        let value = self.fetch_json(url).await?;
        normalize_pages(&value, self.base_url.as_ref())
    }
}

fn derive_base_url(
    obj: &serde_json::Map<String, serde_json::Value>,
    source_url: Option<&str>,
) -> Option<Url> {
    let explicit = json_str(obj, &["baseUrl", "base_url", "apiUrl", "endpoint", "url"])
        .and_then(|raw| Url::parse(&raw).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"));

    let chosen = explicit.or_else(|| {
        source_url
            .and_then(|raw| Url::parse(raw).ok())
            .filter(|u| matches!(u.scheme(), "http" | "https"))
    })?;

    Some(normalize_manifest_base_url(chosen))
}

fn normalize_manifest_base_url(mut url: Url) -> Url {
    url.set_query(None);
    url.set_fragment(None);
    let path = url.path().to_owned();
    let trimmed = if let Some(stripped) = path.strip_suffix("/manifest.json") {
        format!("{stripped}/")
    } else if std::path::Path::new(&path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        let dir = path.rsplit_once('/').map_or("/", |(head, _)| head);
        format!("{dir}/")
    } else if path.ends_with('/') {
        path
    } else {
        format!("{path}/")
    };
    url.set_path(&trimmed);
    url
}

fn derive_primary_catalog(obj: &serde_json::Map<String, serde_json::Value>) -> (String, String) {
    if let Some(first) = obj
        .get("catalogs")
        .and_then(serde_json::Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(serde_json::Value::as_object)
    {
        let ty = json_str(first, &["type"]).unwrap_or_else(|| "manga".to_owned());
        let id = json_str(first, &["id"]).unwrap_or_else(|| "top".to_owned());
        return (ty, id);
    }

    let ty = obj
        .get("types")
        .and_then(serde_json::Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| "manga".to_owned(), str::to_owned);

    (ty, "top".to_owned())
}

fn percent_encode_segment(raw: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(*byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}
