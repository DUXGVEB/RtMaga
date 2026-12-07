//! Brand-agnostic extension repository management, package validation, installation, and lazy
//! [`SourceProvider`] routing service.
//!
//! Validates repository indexes, direct manifest/package URLs, and local files via
//! [`crate::services::extension_runtime::fingerprint`], stages temporary validation work inside an
//! RAII [`StagingTempDir`] so any failure guarantees zero leftover disk artifacts, and executes
//! installed extensions lazily across all 5 sandboxed runtime families.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use mangacore::http::validate_public_http_url;
use mangacore::{ProxyConfig, ScrapeError, normalize_url};
use reqwest::header::{ACCEPT, ETAG, IF_NONE_MATCH};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use thiserror::Error;
use tokio::io::AsyncWriteExt;
use url::Url;

use crate::error::AppError;
use crate::repo::diagnostics::redact_sensitive;
use crate::repo::extensions::{
    ExtensionRepoRow, InstalledExtensionRow, UpsertExtensionRepo, UpsertInstalledExtension,
};
use crate::repo::now_unix_secs;
use crate::repo::sources::SourcePlacement;
use crate::services::extension_runtime::DEFAULT_IDLE_UNLOAD_DURATION;
use crate::services::extension_runtime::fingerprint::{
    MAX_EXTENSION_PACKAGE_BYTES, StagingTempDir, StoredRepoEntry, filename_from_url,
    fingerprint_extension_payload, parse_and_validate_repo_index,
};
use crate::services::extension_runtime::provider::{
    ExtensionCatalogPage, ExtensionChapterEntry, ExtensionMangaDetails, ExtensionPageItem,
    SourceProvider,
};
use crate::services::sources::{SavedSourceView, add_saved_source};
use crate::state::AppState;

/// Outcome of importing a user-provided Direct URL: either an installed extension package
/// or a plain manga website automatically onboarded as a custom saved source.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[non_exhaustive]
pub(crate) enum DirectUrlImportOutcome {
    /// URL resolved to a valid extension package or manifest and was installed.
    Extension { extension: InstalledExtensionView },
    /// URL resolved to a plain manga website domain and was saved as a custom manga source.
    SavedSource { source: Box<SavedSourceView> },
}

/// Maximum number of HTTP redirects followed when fetching a repository or extension URL.
const MAX_HTTP_REDIRECTS: usize = 5;

/// Network connect timeout for repository and package fetches.
const EXTENSION_CONNECT_TIMEOUT: Duration = Duration::from_secs(8);

/// Total network request timeout for repository and package fetches.
const EXTENSION_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Internal runtime kind: cross-platform declarative JSON / HTTP manifest.
pub(crate) const RUNTIME_DECLARATIVE_JSON: &str = "declarative_json";
/// Internal runtime kind: cross-platform JavaScript / TypeScript bundle module.
pub(crate) const RUNTIME_JS_SCRIPT: &str = "js_script";
/// Internal runtime kind: cross-platform Lua script module.
pub(crate) const RUNTIME_LUA_SCRIPT: &str = "lua_script";
/// Internal runtime kind: cross-platform WebAssembly module.
pub(crate) const RUNTIME_WASM_MODULE: &str = "wasm_module";
/// Internal runtime kind: Android APK / DEX bytecode package (Android-only).
pub(crate) const RUNTIME_ANDROID_APK_DEX: &str = "android_apk_dex";

/// Structured error returned by extension and repository IPC commands.
#[derive(Debug, Error, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ExtensionError {
    /// Payload, URL, archive, or manifest is malformed, unrecognized, or unsupported.
    #[error("{message}")]
    InvalidOrUnsupported {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// Extension package requires an operating system runtime unavailable on this device.
    #[error("{message}")]
    UnsupportedHostOs {
        host_os: String,
        required_runtime: String,
        message: String,
    },
    /// Network, DNS, TLS, proxy, or remote HTTP error.
    #[error("{message}")]
    Network { message: String },
    /// Requested repository or installed extension record does not exist.
    #[error("{message}")]
    NotFound { message: String },
    /// Local SQLite database persistence error.
    #[error("{message}")]
    Db { message: String },
    /// Local filesystem I/O or unexpected internal failure.
    #[error("{message}")]
    Internal { message: String },
}

impl ExtensionError {
    pub(crate) fn invalid(message: impl Into<String>, detail: Option<String>) -> Self {
        Self::InvalidOrUnsupported {
            message: message.into(),
            detail,
        }
    }
}

impl From<AppError> for ExtensionError {
    fn from(err: AppError) -> Self {
        match err {
            AppError::NotFound { message } => Self::NotFound { message },
            AppError::Db { message } => Self::Db { message },
            AppError::InvalidUrl { message }
            | AppError::UnsupportedFormat { message }
            | AppError::CorruptedData { message }
            | AppError::NotRecognized { message } => Self::invalid(
                "Invalid or unsupported extension or repository.",
                Some(message),
            ),
            AppError::Network { message }
            | AppError::Timeout { message, .. }
            | AppError::DnsFailure { message, .. }
            | AppError::TlsFailure { message, .. }
            | AppError::HttpError { message, .. }
            | AppError::RateLimited { message, .. }
            | AppError::AccessRestricted { message, .. } => Self::Network { message },
            other => Self::Internal {
                message: other.to_string(),
            },
        }
    }
}

impl From<sqlx::Error> for ExtensionError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db {
            message: err.to_string(),
        }
    }
}

impl From<ScrapeError> for ExtensionError {
    fn from(err: ScrapeError) -> Self {
        match err {
            ScrapeError::InvalidUrl(msg) | ScrapeError::DisallowedHost(msg) => Self::invalid(
                "Invalid or disallowed repository or extension URL.",
                Some(msg),
            ),
            other => Self::Network {
                message: other.to_string(),
            },
        }
    }
}

/// Generic host OS compatibility status exposed to the frontend UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ExtensionHostStatus {
    /// Extension runtime is supported on the current operating system.
    Supported,
    /// Extension runtime is not supported on the current operating system.
    UnsupportedOs,
}

/// Brand-agnostic catalog entry discovered inside a configured extension repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionRepoEntryView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub language: String,
    pub package_url: Option<String>,
    pub host_supported: bool,
}

/// Brand-agnostic repository summary returned to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtensionRepoView {
    pub id: i64,
    pub name: String,
    pub repo_url: String,
    pub last_synced_at: Option<i64>,
    pub enabled: bool,
    pub created_at: i64,
    pub extension_count: usize,
    pub entries: Vec<ExtensionRepoEntryView>,
}

/// Brand-agnostic installed extension summary returned to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstalledExtensionView {
    pub id: i64,
    pub repo_id: Option<i64>,
    pub name: String,
    pub version: String,
    pub language: String,
    pub source_url: Option<String>,
    pub has_local_package: bool,
    pub enabled: bool,
    pub host_status: ExtensionHostStatus,
    pub installed_at: i64,
}

#[derive(Debug)]
enum RemoteFetchOutcome {
    NotModified {
        etag: Option<String>,
    },
    Ok {
        final_url: Url,
        bytes: Vec<u8>,
        etag: Option<String>,
        content_type: Option<String>,
    },
}

/// Returns the normalized host operating system identifier (`"android"`).
#[must_use]
pub(crate) const fn current_host_os() -> &'static str {
    "android"
}

/// Checks whether `runtime_kind` is supported on `host_os`.
///
/// # Errors
///
/// Returns [`ExtensionError::UnsupportedHostOs`] if the package requires a platform-specific
/// runtime unavailable on `host_os`, or [`ExtensionError::InvalidOrUnsupported`] for unknown runtimes.
pub(crate) fn check_host_os_compatibility(
    runtime_kind: &str,
    host_os: &str,
) -> Result<(), ExtensionError> {
    match runtime_kind {
        RUNTIME_DECLARATIVE_JSON | RUNTIME_JS_SCRIPT | RUNTIME_LUA_SCRIPT | RUNTIME_WASM_MODULE => {
            Ok(())
        }
        RUNTIME_ANDROID_APK_DEX => {
            if host_os.eq_ignore_ascii_case("android") {
                Ok(())
            } else {
                Err(ExtensionError::UnsupportedHostOs {
                    host_os: host_os.to_owned(),
                    required_runtime: runtime_kind.to_owned(),
                    message: "This extension is not supported on this operating system.".to_owned(),
                })
            }
        }
        other => Err(ExtensionError::invalid(
            "Invalid or unsupported extension package.",
            Some(format!("unrecognized runtime kind: {other}")),
        )),
    }
}

/// Maps an internal `runtime_kind` to a generic UI host compatibility status.
#[must_use]
pub(crate) fn host_status_for_runtime(runtime_kind: &str, host_os: &str) -> ExtensionHostStatus {
    if check_host_os_compatibility(runtime_kind, host_os).is_ok() {
        ExtensionHostStatus::Supported
    } else {
        ExtensionHostStatus::UnsupportedOs
    }
}

/// Lists all configured extension repositories.
///
/// # Errors
///
/// Returns [`ExtensionError::Db`] on SQLite query failure.
pub(crate) async fn list_extension_repos(
    state: &AppState,
) -> Result<Vec<ExtensionRepoView>, ExtensionError> {
    let rows = state.db.list_extension_repos().await?;
    let host_os = current_host_os();
    Ok(rows
        .into_iter()
        .map(|row| map_repo_view(row, host_os))
        .collect())
}

/// Validates, fetches, and persists an extension repository from `raw_url`.
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the URL or remote payload is not a valid
/// repository index, [`ExtensionError::Network`] on network failure, or [`ExtensionError::Db`] on
/// SQLite failure.
pub(crate) async fn add_extension_repo(
    state: &AppState,
    raw_url: &str,
    custom_name: Option<&str>,
) -> Result<ExtensionRepoView, ExtensionError> {
    let outcome = fetch_remote_bytes(state, raw_url, None).await?;
    let RemoteFetchOutcome::Ok {
        final_url,
        bytes,
        etag,
        ..
    } = outcome
    else {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported repository response.",
            None,
        ));
    };

    let parsed = parse_and_validate_repo_index(&bytes, &final_url)?;
    let chosen_name = custom_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(parsed.name.as_str());
    let serialized_entries =
        serde_json::to_string(&parsed.entries).map_err(|e| ExtensionError::Internal {
            message: format!("failed to serialize repository catalog: {e}"),
        })?;

    let row = state
        .db
        .upsert_extension_repo(&UpsertExtensionRepo {
            name: chosen_name,
            repo_url: final_url.as_str(),
            format_family: parsed.format_family,
            etag: etag.as_deref(),
            last_synced_at: Some(now_unix_secs()),
            enabled: true,
            index_json: Some(&serialized_entries),
        })
        .await?;

    Ok(map_repo_view(row, current_host_os()))
}

/// Refreshes an existing extension repository using conditional `If-None-Match` `ETag` validation.
///
/// # Errors
///
/// Returns [`ExtensionError::NotFound`] if the repository ID does not exist,
/// [`ExtensionError::InvalidOrUnsupported`] if the updated payload is invalid,
/// [`ExtensionError::Network`] on network error, or [`ExtensionError::Db`] on SQLite failure.
pub(crate) async fn refresh_extension_repo(
    state: &AppState,
    id: i64,
) -> Result<ExtensionRepoView, ExtensionError> {
    let existing = state
        .db
        .get_extension_repo_by_id(id)
        .await?
        .ok_or_else(|| ExtensionError::NotFound {
            message: format!("Repository {id} was not found."),
        })?;

    let outcome = fetch_remote_bytes(state, &existing.repo_url, existing.etag.as_deref()).await?;
    let now = now_unix_secs();

    let updated = match outcome {
        RemoteFetchOutcome::NotModified { etag } => {
            state
                .db
                .update_extension_repo_sync(
                    id,
                    None,
                    &existing.format_family,
                    etag.as_deref().or(existing.etag.as_deref()),
                    now,
                    None,
                )
                .await?
        }
        RemoteFetchOutcome::Ok {
            final_url,
            bytes,
            etag,
            ..
        } => {
            let parsed = parse_and_validate_repo_index(&bytes, &final_url)?;
            let serialized_entries =
                serde_json::to_string(&parsed.entries).map_err(|e| ExtensionError::Internal {
                    message: format!("failed to serialize repository catalog: {e}"),
                })?;
            state
                .db
                .update_extension_repo_sync(
                    id,
                    None,
                    parsed.format_family,
                    etag.as_deref(),
                    now,
                    Some(&serialized_entries),
                )
                .await?
        }
    };

    Ok(map_repo_view(updated, current_host_os()))
}

/// Removes a configured extension repository by ID.
///
/// # Errors
///
/// Returns [`ExtensionError::NotFound`] if the repository does not exist or [`ExtensionError::Db`]
/// on SQLite failure.
pub(crate) async fn remove_extension_repo(state: &AppState, id: i64) -> Result<(), ExtensionError> {
    let deleted = state.db.delete_extension_repo(id).await?;
    if !deleted {
        return Err(ExtensionError::NotFound {
            message: format!("Repository {id} was not found."),
        });
    }
    Ok(())
}

/// Lists all installed extensions.
///
/// # Errors
///
/// Returns [`ExtensionError::Db`] on SQLite query failure.
pub(crate) async fn list_installed_extensions(
    state: &AppState,
) -> Result<Vec<InstalledExtensionView>, ExtensionError> {
    let rows = state.db.list_installed_extensions().await?;
    let host_os = current_host_os();
    Ok(rows
        .into_iter()
        .map(|row| map_installed_extension_view(row, host_os))
        .collect())
}

/// Downloads, validates, and installs an extension from a direct manifest or package URL.
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] for invalid URLs or unsupported payloads,
/// [`ExtensionError::UnsupportedHostOs`] if the package runtime is unsupported on this OS,
/// [`ExtensionError::Network`] on network error, or [`ExtensionError::Db`] on SQLite failure.
pub(crate) async fn import_extension_from_url(
    state: &AppState,
    raw_url: &str,
    repo_id: Option<i64>,
) -> Result<InstalledExtensionView, ExtensionError> {
    let outcome = fetch_remote_bytes(state, raw_url, None).await?;
    let RemoteFetchOutcome::Ok {
        final_url, bytes, ..
    } = outcome
    else {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported extension package.",
            None,
        ));
    };

    let inferred_name = filename_from_url(&final_url);
    install_validated_bytes(
        state,
        &bytes,
        inferred_name.as_deref(),
        Some(final_url.as_str()),
        repo_id,
    )
    .await
}

const EXTENSION_PACKAGE_SUFFIXES: &[&str] = &[
    ".json", ".wasm", ".apk", ".zip", ".cs3", ".aix", ".stt", ".js", ".mjs", ".cjs", ".ts", ".lua",
    ".dex", ".jar", ".tgz", ".gz",
];

fn looks_like_package_or_code_url(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().to_ascii_lowercase();
    if EXTENSION_PACKAGE_SUFFIXES
        .iter()
        .any(|ext| path.ends_with(ext))
    {
        return true;
    }
    if host == "raw.githubusercontent.com"
        || host == "gist.githubusercontent.com"
        || ((host == "github.com" || host == "gitlab.com")
            && (path.contains("/blob/") || path.contains("/raw/") || path.contains("/releases/")))
    {
        return true;
    }
    false
}

fn payload_looks_like_html_document(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    let head: String = trimmed.chars().take(64).collect();
    let lower = head.to_ascii_lowercase();
    lower.starts_with("<!doctype html")
        || lower.starts_with("<html")
        || lower.starts_with("<head")
        || lower.starts_with("<body")
        || lower.starts_with("<!--")
}

/// Imports a Direct URL as an extension package, or automatically converts plain manga website
/// domains (such as `https://example.org`) into a custom saved manga source.
///
/// # Errors
///
/// Returns [`ExtensionError`] on invalid/disallowed URL, invalid package payload, or database error.
pub(crate) async fn import_direct_url_or_source(
    state: &AppState,
    raw_url: &str,
) -> Result<DirectUrlImportOutcome, ExtensionError> {
    let parsed = normalize_url(raw_url)?;
    validate_public_http_url(&parsed)?;

    let is_plain_domain_candidate = !looks_like_package_or_code_url(&parsed);

    match fetch_remote_bytes(state, parsed.as_str(), None).await {
        Ok(RemoteFetchOutcome::Ok {
            final_url,
            bytes,
            content_type,
            ..
        }) => {
            let inferred_name = filename_from_url(&final_url);
            let is_html_ct = content_type.as_deref().is_some_and(|ct| {
                let lower = ct.to_ascii_lowercase();
                lower.contains("text/html") || lower.contains("application/xhtml+xml")
            });
            match install_validated_bytes(
                state,
                &bytes,
                inferred_name.as_deref(),
                Some(final_url.as_str()),
                None,
            )
            .await
            {
                Ok(extension) => Ok(DirectUrlImportOutcome::Extension { extension }),
                Err(ExtensionError::InvalidOrUnsupported { .. })
                    if is_plain_domain_candidate
                        && !looks_like_package_or_code_url(&final_url)
                        && (is_html_ct || payload_looks_like_html_document(&bytes)) =>
                {
                    let source =
                        add_saved_source(state, final_url.as_str(), None, SourcePlacement::Auto)
                            .await
                            .map_err(|e| ExtensionError::Network {
                                message: e.to_string(),
                            })?;
                    Ok(DirectUrlImportOutcome::SavedSource {
                        source: Box::new(source),
                    })
                }
                Err(err) => Err(err),
            }
        }
        Ok(RemoteFetchOutcome::NotModified { .. }) => Err(ExtensionError::invalid(
            "Invalid or unsupported extension package.",
            None,
        )),
        Err(fetch_err) => {
            // Plain manga websites (including catalog/series subpaths behind Cloudflare or
            // rotating mirrors like `example.org`) onboard via RtMaga's DoH/mirror pipeline.
            if is_plain_domain_candidate && parsed.host_str().is_some() {
                let source = add_saved_source(state, parsed.as_str(), None, SourcePlacement::Auto)
                    .await
                    .map_err(|e| ExtensionError::Network {
                        message: e.to_string(),
                    })?;
                return Ok(DirectUrlImportOutcome::SavedSource {
                    source: Box::new(source),
                });
            }
            Err(fetch_err)
        }
    }
}

/// Validates and installs an extension from either a local filesystem `path` or a Base64-encoded
/// file payload (for `WebView` file pickers that do not expose filesystem paths).
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] for missing/invalid/unsupported files,
/// [`ExtensionError::UnsupportedHostOs`] if the package runtime is unsupported on this OS, or
/// [`ExtensionError::Db`] / [`ExtensionError::Internal`] on persistence or I/O failure.
pub(crate) async fn import_extension_from_file(
    state: &AppState,
    path: Option<&str>,
    file_name: Option<&str>,
    bytes_base64: Option<&str>,
) -> Result<InstalledExtensionView, ExtensionError> {
    let (bytes, resolved_name) =
        if let Some(raw_path) = path.map(str::trim).filter(|p| !p.is_empty()) {
            let path_buf = PathBuf::from(raw_path);
            let derived_name = file_name
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    path_buf
                        .file_name()
                        .and_then(|s| s.to_str())
                        .map(str::to_owned)
                });

            let data = tokio::task::spawn_blocking(move || read_bounded_local_file(&path_buf))
                .await
                .map_err(|e| ExtensionError::Internal {
                    message: format!("failed to read local extension file: {e}"),
                })??;
            (data, derived_name)
        } else if let Some(raw_b64) = bytes_base64.map(str::trim).filter(|s| !s.is_empty()) {
            let max_b64_len = (MAX_EXTENSION_PACKAGE_BYTES / 3).saturating_mul(4) + 16;
            if raw_b64.len() > max_b64_len {
                return Err(ExtensionError::invalid(
                    "Extension file exceeds the maximum allowed size (32 MiB).",
                    None,
                ));
            }
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(raw_b64)
                .map_err(|_| {
                    ExtensionError::invalid(
                        "Invalid or corrupted extension file upload.",
                        Some("base64 decoding failed".to_owned()),
                    )
                })?;
            let derived_name = file_name
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            (decoded, derived_name)
        } else {
            return Err(ExtensionError::invalid(
                "No extension file was selected.",
                None,
            ));
        };

    install_validated_bytes(state, &bytes, resolved_name.as_deref(), None, None).await
}

/// Enables or disables an installed extension, automatically unloading its runtime when disabled.
///
/// # Errors
///
/// Returns [`ExtensionError::NotFound`] if the extension ID does not exist or [`ExtensionError::Db`]
/// on SQLite failure.
#[expect(
    clippy::fn_params_excessive_bools,
    reason = "Tauri IPC command toggle maps directly to boolean enabled state"
)]
pub(crate) async fn set_extension_enabled(
    state: &AppState,
    app: Option<&AppHandle>,
    id: i64,
    enabled: bool,
) -> Result<InstalledExtensionView, ExtensionError> {
    let row = state
        .db
        .set_installed_extension_enabled(id, enabled)
        .await?;
    if !enabled {
        let _ = state.ext_runtime.unload_extension(id, app).await;
    }
    Ok(map_installed_extension_view(row, current_host_os()))
}

/// Uninstalls an extension, unloads its runtime, and cleans up any locally persisted artifact.
///
/// # Errors
///
/// Returns [`ExtensionError::NotFound`] if the extension ID does not exist or [`ExtensionError::Db`]
/// on SQLite failure.
pub(crate) async fn remove_installed_extension(
    state: &AppState,
    app: Option<&AppHandle>,
    id: i64,
) -> Result<(), ExtensionError> {
    let removed = state.db.delete_installed_extension(id).await?;
    let Some(row) = removed else {
        return Err(ExtensionError::NotFound {
            message: format!("Extension {id} was not found."),
        });
    };

    // Unload after deleting the DB row so no concurrent query can reload it, and before removing
    // the managed package file so no active runtime or Android DexClassLoader holds open handles.
    let _ = state.ext_runtime.unload_extension(id, app).await;
    if let Some(pkg_path) = row.package_path {
        cleanup_managed_package_file(&state.data_dir, Path::new(&pkg_path)).await;
    }
    Ok(())
}

/// Queries the paginated catalog of an installed extension through its lazy sandboxed runtime.
///
/// # Errors
///
/// Returns [`ExtensionError`] if the extension is missing, disabled, incompatible with the host OS,
/// or fails execution.
pub(crate) async fn extension_catalog(
    state: &AppState,
    app: Option<&AppHandle>,
    extension_id: i64,
    page: u32,
) -> Result<ExtensionCatalogPage, ExtensionError> {
    let provider = resolve_extension_provider(state, app, extension_id).await?;
    provider.catalog(page.max(1)).await
}

/// Searches titles inside an installed extension through its lazy sandboxed runtime.
///
/// # Errors
///
/// Returns [`ExtensionError`] if the extension is missing, disabled, incompatible with the host OS,
/// or fails execution.
pub(crate) async fn extension_search(
    state: &AppState,
    app: Option<&AppHandle>,
    extension_id: i64,
    query: &str,
    page: u32,
) -> Result<ExtensionCatalogPage, ExtensionError> {
    let provider = resolve_extension_provider(state, app, extension_id).await?;
    provider.search(query, page.max(1)).await
}

/// Fetches rich title metadata (`age_rating`, `scanlation_group`, etc.) from an installed extension.
///
/// # Errors
///
/// Returns [`ExtensionError`] if the extension is missing, disabled, incompatible with the host OS,
/// or fails execution.
pub(crate) async fn extension_manga_details(
    state: &AppState,
    app: Option<&AppHandle>,
    extension_id: i64,
    manga_id: &str,
) -> Result<ExtensionMangaDetails, ExtensionError> {
    let provider = resolve_extension_provider(state, app, extension_id).await?;
    provider.manga_details(manga_id).await
}

/// Fetches chapter listings (including [`mangacore::ChapterAccessState`]) from an installed extension.
///
/// # Errors
///
/// Returns [`ExtensionError`] if the extension is missing, disabled, incompatible with the host OS,
/// or fails execution.
pub(crate) async fn extension_chapters(
    state: &AppState,
    app: Option<&AppHandle>,
    extension_id: i64,
    manga_id: &str,
) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
    let provider = resolve_extension_provider(state, app, extension_id).await?;
    provider.chapters(manga_id).await
}

/// Resolves ordered chapter media pages from an installed extension.
///
/// # Errors
///
/// Returns [`ExtensionError`] if the extension is missing, disabled, incompatible with the host OS,
/// or fails execution.
pub(crate) async fn extension_pages(
    state: &AppState,
    app: Option<&AppHandle>,
    extension_id: i64,
    chapter_id: &str,
) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
    let provider = resolve_extension_provider(state, app, extension_id).await?;
    provider.pages(chapter_id).await
}

/// Unloads idle extension runtimes from RAM and returns the number of runtimes evicted.
pub(crate) async fn unload_idle_extension_runtimes(
    state: &AppState,
    app: Option<&AppHandle>,
    max_idle_secs: Option<u64>,
) -> usize {
    let duration = max_idle_secs.map_or(DEFAULT_IDLE_UNLOAD_DURATION, Duration::from_secs);
    state.ext_runtime.unload_idle_runtimes(duration, app).await
}

async fn resolve_extension_provider(
    state: &AppState,
    app: Option<&AppHandle>,
    extension_id: i64,
) -> Result<Arc<dyn SourceProvider>, ExtensionError> {
    let row = state
        .db
        .get_installed_extension_by_id(extension_id)
        .await?
        .ok_or_else(|| ExtensionError::NotFound {
            message: format!("Extension {extension_id} was not found."),
        })?;
    let proxy_cfg = state.current_settings().await.proxy;
    state.ext_runtime.get_or_load(&row, app, &proxy_cfg).await
}

/// Validates and stages raw payload bytes inside an RAII [`StagingTempDir`], persisting the package
/// and SQLite record only after all fingerprint and OS compatibility checks pass. Any error purges
/// 100% of temporary artifacts cleanly.
async fn install_validated_bytes(
    state: &AppState,
    bytes: &[u8],
    file_name: Option<&str>,
    source_url: Option<&str>,
    repo_id: Option<i64>,
) -> Result<InstalledExtensionView, ExtensionError> {
    let host_os = current_host_os();
    let extensions_root = state.data_dir.join("extensions");
    let staging = StagingTempDir::create_under(&extensions_root)?;

    // Write staged verification payload so any failure during inspection tests/exercises atomic cleanup.
    let _staged_copy = staging.write_staged_file(file_name.unwrap_or("payload.bin"), bytes)?;

    let parsed = fingerprint_extension_payload(bytes, file_name, source_url, host_os)?;
    let runtime_kind = parsed.runtime_family.as_runtime_kind();

    let package_path = if parsed.persist_raw_bytes {
        Some(persist_package_bytes(&state.data_dir, bytes, parsed.storage_ext).await?)
    } else {
        None
    };

    let upsert_res = state
        .db
        .upsert_installed_extension(&UpsertInstalledExtension {
            repo_id,
            name: &parsed.name,
            version: &parsed.version,
            language: &parsed.language,
            source_url,
            package_path: package_path.as_deref(),
            runtime_kind,
            manifest_json: &parsed.manifest_json,
            enabled: true,
        })
        .await;

    let row = match upsert_res {
        Ok(saved) => saved,
        Err(err) => {
            if let Some(pkg) = package_path.as_deref() {
                cleanup_managed_package_file(&state.data_dir, Path::new(pkg)).await;
            }
            return Err(ExtensionError::from(err));
        }
    };

    // If this install updated an existing extension ID, immediately evict any prior warm runtime.
    let _ = state.ext_runtime.unload_extension(row.id, None).await;
    staging.cleanup_now();
    Ok(map_installed_extension_view(row, host_os))
}

fn read_bounded_local_file(path: &Path) -> Result<Vec<u8>, ExtensionError> {
    let meta = std::fs::metadata(path).map_err(|e| {
        ExtensionError::invalid(
            "Unable to open the selected extension file.",
            Some(redact_sensitive(&e.to_string())),
        )
    })?;
    if !meta.is_file() {
        return Err(ExtensionError::invalid(
            "Selected path is not a file.",
            None,
        ));
    }
    let max_u64 = u64::try_from(MAX_EXTENSION_PACKAGE_BYTES).unwrap_or(u64::MAX);
    if meta.len() == 0 {
        return Err(ExtensionError::invalid(
            "Selected extension file is empty.",
            None,
        ));
    }
    if meta.len() > max_u64 {
        return Err(ExtensionError::invalid(
            "Extension file exceeds the maximum allowed size (32 MiB).",
            None,
        ));
    }

    let mut file = std::fs::File::open(path).map_err(|e| {
        ExtensionError::invalid(
            "Unable to read the selected extension file.",
            Some(redact_sensitive(&e.to_string())),
        )
    })?;
    let cap = usize::try_from(meta.len()).unwrap_or(0);
    let mut buf = Vec::with_capacity(cap.min(MAX_EXTENSION_PACKAGE_BYTES));
    let mut limited = (&mut file).take(max_u64.saturating_add(1));
    limited
        .read_to_end(&mut buf)
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed reading extension file: {e}"),
        })?;
    if buf.len() > MAX_EXTENSION_PACKAGE_BYTES {
        return Err(ExtensionError::invalid(
            "Extension file exceeds the maximum allowed size (32 MiB).",
            None,
        ));
    }
    Ok(buf)
}

async fn persist_package_bytes(
    data_dir: &Path,
    bytes: &[u8],
    ext: &str,
) -> Result<String, ExtensionError> {
    let ext_dir = data_dir.join("extensions");
    tokio::fs::create_dir_all(&ext_dir)
        .await
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to prepare extensions directory: {e}"),
        })?;

    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(24);
    for byte in digest.iter().take(12) {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }

    let safe_ext = ext
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>();
    let filename = if safe_ext.is_empty() {
        format!("pkg_{hex}.bin")
    } else {
        format!("pkg_{hex}.{safe_ext}")
    };

    let target = ext_dir.join(&filename);
    let tmp = ext_dir.join(format!("{filename}.tmp"));
    let mut file = tokio::fs::File::create(&tmp)
        .await
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to create extension package file: {e}"),
        })?;
    if let Err(err) = file.write_all(bytes).await {
        drop(file);
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ExtensionError::Internal {
            message: format!("failed to write extension package file: {err}"),
        });
    }
    if let Err(err) = file.flush().await {
        drop(file);
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ExtensionError::Internal {
            message: format!("failed to flush extension package file: {err}"),
        });
    }
    drop(file);

    if let Err(err) = tokio::fs::rename(&tmp, &target).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(ExtensionError::Internal {
            message: format!("failed to commit extension package file: {err}"),
        });
    }

    Ok(target.to_string_lossy().into_owned())
}

async fn cleanup_managed_package_file(data_dir: &Path, candidate: &Path) {
    let managed_root = data_dir.join("extensions");
    let Ok(root_canon) = tokio::fs::canonicalize(&managed_root).await else {
        return;
    };
    let Ok(file_canon) = tokio::fs::canonicalize(candidate).await else {
        return;
    };
    if file_canon.starts_with(&root_canon) && file_canon.is_file() {
        let _ = tokio::fs::remove_file(&file_canon).await;
    }
}

async fn fetch_remote_bytes(
    state: &AppState,
    raw_url: &str,
    if_none_match: Option<&str>,
) -> Result<RemoteFetchOutcome, ExtensionError> {
    let url = normalize_url(raw_url)?;
    validate_public_http_url(&url)?;
    let proxy_cfg = state.current_settings().await.proxy;
    let client = build_extension_http_client(&url, &proxy_cfg)?;

    let mut req = client.get(url.clone()).header(
        ACCEPT,
        "application/json, application/octet-stream, */*;q=0.8",
    );
    if let Some(etag) = if_none_match.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header(IF_NONE_MATCH, etag);
    }

    let mut resp = req.send().await.map_err(|e| ExtensionError::Network {
        message: format!(
            "Failed to reach remote endpoint: {}",
            redact_sensitive(&e.to_string())
        ),
    })?;

    let resp_etag = resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let resp_content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);

    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(RemoteFetchOutcome::NotModified { etag: resp_etag });
    }

    if !resp.status().is_success() {
        return Err(ExtensionError::Network {
            message: format!("Remote server returned HTTP {}.", resp.status().as_u16()),
        });
    }

    let final_url = resp.url().clone();
    validate_public_http_url(&final_url)?;

    if let Some(content_len) = resp.content_length() {
        let max_u64 = u64::try_from(MAX_EXTENSION_PACKAGE_BYTES).unwrap_or(u64::MAX);
        if content_len > max_u64 {
            return Err(ExtensionError::invalid(
                "Remote extension payload exceeds the maximum allowed size (32 MiB).",
                None,
            ));
        }
    }

    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| ExtensionError::Network {
        message: format!(
            "Failed while downloading payload: {}",
            redact_sensitive(&e.to_string())
        ),
    })? {
        if body.len().saturating_add(chunk.len()) > MAX_EXTENSION_PACKAGE_BYTES {
            return Err(ExtensionError::invalid(
                "Remote extension payload exceeds the maximum allowed size (32 MiB).",
                None,
            ));
        }
        body.extend_from_slice(&chunk);
    }

    Ok(RemoteFetchOutcome::Ok {
        final_url,
        bytes: body,
        etag: resp_etag,
        content_type: resp_content_type,
    })
}

fn build_extension_http_client(
    url: &Url,
    proxy_cfg: &ProxyConfig,
) -> Result<reqwest::Client, ExtensionError> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= MAX_HTTP_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if let Err(err) = validate_public_http_url(attempt.url()) {
            return attempt.error(err.to_string());
        }
        attempt.follow()
    });

    let mut builder = reqwest::Client::builder()
        .user_agent(mangacore::http::DEFAULT_USER_AGENT)
        .connect_timeout(EXTENSION_CONNECT_TIMEOUT)
        .timeout(EXTENSION_REQUEST_TIMEOUT)
        .redirect(redirect_policy);

    if let Some((endpoint, allow_fallback)) = proxy_cfg.resolve_for_url(url) {
        match endpoint.sanitized_url() {
            Ok(proxy_url) => {
                let mut proxy =
                    reqwest::Proxy::all(&proxy_url).map_err(|e| ExtensionError::Network {
                        message: format!("Invalid proxy configuration: {e}"),
                    })?;
                if let Some(user) = endpoint.username.as_deref().map(str::trim)
                    && !user.is_empty()
                {
                    proxy = proxy.basic_auth(user, endpoint.password.as_deref().unwrap_or(""));
                }
                builder = builder.proxy(proxy);
            }
            Err(err) if !allow_fallback => {
                return Err(ExtensionError::Network {
                    message: format!("Configured proxy is invalid: {err}"),
                });
            }
            Err(_) => {
                builder = builder.no_proxy();
            }
        }
    } else {
        builder = builder.no_proxy();
    }

    builder.build().map_err(|e| ExtensionError::Internal {
        message: format!("failed to build HTTP client: {e}"),
    })
}

fn map_repo_view(row: ExtensionRepoRow, host_os: &str) -> ExtensionRepoView {
    let stored_entries = row
        .index_json
        .as_deref()
        .and_then(|raw| serde_json::from_str::<Vec<StoredRepoEntry>>(raw).ok())
        .unwrap_or_default();

    let entries: Vec<ExtensionRepoEntryView> = stored_entries
        .into_iter()
        .map(|entry| {
            let host_supported = check_host_os_compatibility(&entry.runtime_kind, host_os).is_ok();
            ExtensionRepoEntryView {
                id: entry.id,
                name: entry.name,
                version: entry.version,
                language: entry.language,
                package_url: entry.package_url,
                host_supported,
            }
        })
        .collect();

    let extension_count = entries.len();
    ExtensionRepoView {
        id: row.id,
        name: row.name,
        repo_url: row.repo_url,
        last_synced_at: row.last_synced_at,
        enabled: row.enabled != 0,
        created_at: row.created_at,
        extension_count,
        entries,
    }
}

fn map_installed_extension_view(
    row: InstalledExtensionRow,
    host_os: &str,
) -> InstalledExtensionView {
    let host_status = host_status_for_runtime(&row.runtime_kind, host_os);
    InstalledExtensionView {
        id: row.id,
        repo_id: row.repo_id,
        name: row.name,
        version: row.version,
        language: row.language,
        source_url: row.source_url,
        has_local_package: row
            .package_path
            .as_deref()
            .is_some_and(|p| !p.trim().is_empty()),
        enabled: row.enabled != 0,
        host_status,
        installed_at: row.installed_at,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::time::Duration;

    use async_trait::async_trait;
    use mangacore::ChapterAccessState;
    use url::Url;

    use super::*;
    use crate::services::extension_runtime::ExtensionRuntimePool;
    use crate::services::extension_runtime::fingerprint::{
        EcosystemAdapter, RuntimeFamily, StagingTempDir, fingerprint_extension_payload,
        parse_and_validate_repo_index,
    };
    use crate::services::extension_runtime::http_manifest::HttpManifestProvider;
    use crate::services::extension_runtime::js_runtime::JsSourceProvider;
    use crate::services::extension_runtime::lua_runtime::LuaSourceProvider;
    use crate::services::extension_runtime::provider::{
        SandboxedHttpRequest, SandboxedHttpResponse, SandboxedHttpTransport, SourceProvider,
    };
    use crate::services::extension_runtime::wasm_runtime::WasmSourceProvider;

    /// Deterministic offline mock HTTP transport for sandboxed runtime execution tests.
    #[derive(Debug)]
    struct MockHttpTransport {
        routes: HashMap<String, Vec<u8>>,
    }

    impl MockHttpTransport {
        fn new(entries: &[(&str, &str)]) -> Arc<Self> {
            let mut routes = HashMap::new();
            for (k, v) in entries {
                routes.insert((*k).to_owned(), v.as_bytes().to_vec());
            }
            Arc::new(Self { routes })
        }
    }

    #[async_trait]
    impl SandboxedHttpTransport for MockHttpTransport {
        async fn send(
            &self,
            request: SandboxedHttpRequest,
        ) -> Result<SandboxedHttpResponse, ExtensionError> {
            let Some(body) = self.routes.get(&request.url) else {
                return Err(ExtensionError::Network {
                    message: format!("mock route missing for {}", request.url),
                });
            };
            Ok(SandboxedHttpResponse {
                status: 200,
                final_url: request.url,
                body: body.clone(),
            })
        }
    }

    /// Builds a valid uncompressed (Stored) ZIP archive in memory for offline unit tests.
    fn build_stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();

        for (name, data) in files {
            let local_offset = u32::try_from(out.len()).expect("test zip offset fits u32");
            let name_bytes = name.as_bytes();
            let name_len = u16::try_from(name_bytes.len()).expect("test name fits u16");
            let data_len = u32::try_from(data.len()).expect("test payload fits u32");
            let crc = crc32fast::hash(data);

            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20_u16.to_le_bytes());
            out.extend_from_slice(&0_u16.to_le_bytes());
            out.extend_from_slice(&0_u16.to_le_bytes());
            out.extend_from_slice(&0_u16.to_le_bytes());
            out.extend_from_slice(&0_u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&data_len.to_le_bytes());
            out.extend_from_slice(&data_len.to_le_bytes());
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(&0_u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20_u16.to_le_bytes());
            central.extend_from_slice(&20_u16.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&data_len.to_le_bytes());
            central.extend_from_slice(&data_len.to_le_bytes());
            central.extend_from_slice(&name_len.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&0_u16.to_le_bytes());
            central.extend_from_slice(&0_u32.to_le_bytes());
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_offset = u32::try_from(out.len()).expect("test cd offset fits u32");
        let cd_size = u32::try_from(central.len()).expect("test cd size fits u32");
        let count = u16::try_from(files.len()).expect("test entry count fits u16");
        out.extend_from_slice(&central);

        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out
    }

    fn encode_uleb128(mut value: usize, out: &mut Vec<u8>) {
        loop {
            let mut byte = u8::try_from(value & 0x7F).expect("7-bit mask fits u8");
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn encode_sleb128_i64(mut value: i64, out: &mut Vec<u8>) {
        loop {
            let mut byte = u8::try_from(value & 0x7F).expect("7-bit mask fits u8");
            value >>= 7;
            let sign_bit = (byte & 0x40) != 0;
            if (value == 0 && !sign_bit) || (value == -1 && sign_bit) {
                out.push(byte);
                break;
            }
            byte |= 0x80;
            out.push(byte);
        }
    }

    fn push_wasm_section(wasm: &mut Vec<u8>, id: u8, payload: &[u8]) {
        wasm.push(id);
        encode_uleb128(payload.len(), wasm);
        wasm.extend_from_slice(payload);
    }

    /// Encodes a valid synthetic WebAssembly v1 binary exporting `"memory"` and zero-arg JSON
    /// handlers (`rtmaga_catalog`, `rtmaga_manga_details`, `rtmaga_chapters`, `rtmaga_pages`).
    fn build_synthetic_wasm_provider_module(
        catalog_json: &str,
        details_json: &str,
        chapters_json: &str,
        pages_json: &str,
    ) -> Vec<u8> {
        let mut data_blob = Vec::new();
        let payloads = [catalog_json, details_json, chapters_json, pages_json];
        let mut slices = Vec::with_capacity(payloads.len());
        let base_offset: usize = 64;
        for json in payloads {
            let ptr = base_offset + data_blob.len();
            let bytes = json.as_bytes();
            data_blob.extend_from_slice(bytes);
            slices.push((ptr, bytes.len()));
        }

        let mut wasm = b"\0asm\x01\x00\x00\x00".to_vec();

        // Section 1 (Type): 1 func type `() -> i64`
        push_wasm_section(&mut wasm, 1, &[0x01, 0x60, 0x00, 0x01, 0x7E]);

        // Section 3 (Function): 4 functions using type index 0
        push_wasm_section(&mut wasm, 3, &[0x04, 0x00, 0x00, 0x00, 0x00]);

        // Section 5 (Memory): 1 memory with min 1 page (64 KiB)
        push_wasm_section(&mut wasm, 5, &[0x01, 0x00, 0x01]);

        // Section 7 (Export): memory + 4 action functions
        let mut export_sec = vec![0x05];
        let exports: &[(&str, u8, u8)] = &[
            ("memory", 0x02, 0),
            ("rtmaga_catalog", 0x00, 0),
            ("rtmaga_manga_details", 0x00, 1),
            ("rtmaga_chapters", 0x00, 2),
            ("rtmaga_pages", 0x00, 3),
        ];
        for (name, kind, idx) in exports {
            encode_uleb128(name.len(), &mut export_sec);
            export_sec.extend_from_slice(name.as_bytes());
            export_sec.push(*kind);
            export_sec.push(*idx);
        }
        push_wasm_section(&mut wasm, 7, &export_sec);

        // Section 10 (Code): 4 function bodies returning packed `(ptr << 32) | len`
        let mut code_sec = vec![0x04];
        for (ptr, len) in slices {
            let packed_u64 = (u64::try_from(ptr).expect("ptr fits u64") << 32)
                | u64::try_from(len).expect("len fits u64");
            let encoded_ret = i64::from_ne_bytes(packed_u64.to_ne_bytes());
            let mut body = vec![0x00, 0x42]; // 0 locals, i64.const
            encode_sleb128_i64(encoded_ret, &mut body);
            body.push(0x0B); // end
            encode_uleb128(body.len(), &mut code_sec);
            code_sec.extend_from_slice(&body);
        }
        push_wasm_section(&mut wasm, 10, &code_sec);

        // Section 11 (Data): active segment at linear memory offset `base_offset`
        let mut data_sec = vec![0x01, 0x00, 0x41];
        encode_sleb128_i64(
            i64::try_from(base_offset).expect("base offset fits i64"),
            &mut data_sec,
        );
        data_sec.push(0x0B);
        encode_uleb128(data_blob.len(), &mut data_sec);
        data_sec.extend_from_slice(&data_blob);
        push_wasm_section(&mut wasm, 11, &data_sec);

        wasm
    }

    /// Encodes a synthetic infinite-loop WASM module to prove fuel metering stops runaway code.
    fn build_infinite_loop_wasm_module() -> Vec<u8> {
        let mut wasm = b"\0asm\x01\x00\x00\x00".to_vec();
        push_wasm_section(&mut wasm, 1, &[0x01, 0x60, 0x00, 0x01, 0x7E]);
        push_wasm_section(&mut wasm, 3, &[0x01, 0x00]);
        push_wasm_section(&mut wasm, 5, &[0x01, 0x00, 0x01]);
        let mut export_sec = vec![0x02];
        for (name, kind, idx) in [("memory", 0x02_u8, 0_u8), ("rtmaga_catalog", 0x00, 0)] {
            encode_uleb128(name.len(), &mut export_sec);
            export_sec.extend_from_slice(name.as_bytes());
            export_sec.push(kind);
            export_sec.push(idx);
        }
        push_wasm_section(&mut wasm, 7, &export_sec);
        // Body: (loop (br 0)) (i64.const 0)
        let body = [0x00, 0x03, 0x40, 0x0C, 0x00, 0x0B, 0x42, 0x00, 0x0B];
        let mut code_sec = vec![0x01];
        encode_uleb128(body.len(), &mut code_sec);
        code_sec.extend_from_slice(&body);
        push_wasm_section(&mut wasm, 10, &code_sec);
        wasm
    }

    #[test]
    fn extension_error_size_is_compact() {
        assert!(
            std::mem::size_of::<ExtensionError>() <= 128,
            "ExtensionError must stay within clippy::result_large_err threshold"
        );
    }

    #[test]
    fn validates_repository_index_and_resolves_relative_urls() {
        let repo_url = Url::parse("https://repo.example.com/catalog/index.json")
            .expect("valid sample repo url");
        let body = br#"{
            "name": "Example Catalog",
            "extensions": [
                {
                    "id": "ext.alpha",
                    "name": "Alpha Reader",
                    "version": "2.1.0",
                    "lang": "en",
                    "packageUrl": "packages/alpha.json"
                },
                {
                    "name": "Mobile Pack",
                    "pkg": "org.example.mobile",
                    "apk": "mobile-v1.apk",
                    "version": "1.0.4",
                    "lang": "vi"
                }
            ]
        }"#;

        let parsed = parse_and_validate_repo_index(body, &repo_url)
            .expect("valid repository index must parse");
        assert_eq!(parsed.name, "Example Catalog", "repo title must match");
        assert_eq!(parsed.entries.len(), 2, "both entries must be parsed");
        assert_eq!(
            parsed.entries[0].package_url.as_deref(),
            Some("https://repo.example.com/catalog/packages/alpha.json"),
            "relative packageUrl must resolve cleanly"
        );
        assert_eq!(
            parsed.entries[1].package_url.as_deref(),
            Some("https://repo.example.com/catalog/apk/mobile-v1.apk"),
            "apk filename must resolve under apk/ relative path"
        );
        assert_eq!(
            parsed.entries[1].runtime_kind, RUNTIME_ANDROID_APK_DEX,
            "apk entry must classify as android dex runtime"
        );
    }

    #[test]
    fn rejects_invalid_or_malformed_repository_payloads() {
        let repo_url =
            Url::parse("https://repo.example.com/index.json").expect("valid sample repo url");

        let cases: &[(&str, &[u8])] = &[
            ("empty", b""),
            (
                "html",
                b"<!DOCTYPE html><html><body>Not found</body></html>",
            ),
            ("malformed json", b"{\"extensions\": ["),
            ("empty array", b"[]"),
            ("arbitrary object", b"{\"hello\": \"world\"}"),
            ("entries lacking schema", b"[{\"foo\": \"bar\"}]"),
        ];

        for (label, payload) in cases {
            let err = parse_and_validate_repo_index(payload, &repo_url)
                .expect_err("invalid repository payload must be rejected");
            assert!(
                matches!(err, ExtensionError::InvalidOrUnsupported { .. }),
                "case '{label}' must fail with InvalidOrUnsupported, got: {err:?}"
            );
        }
    }

    #[test]
    fn fingerprints_dex_wasm_and_lua_ecosystems() {
        // 1. JVM / DEX / APK family (on Android host)
        let apk_tachiyomi = build_stored_zip(&[
            (
                "AndroidManifest.xml",
                b"\x03\x00\x08\x00eu.kanade.tachiyomi.extension",
            ),
            ("classes.dex", b"dex\n035\x00stub"),
        ]);
        let fp_tachi =
            fingerprint_extension_payload(&apk_tachiyomi, Some("sample.apk"), None, "android")
                .expect("apk must fingerprint on android");
        assert_eq!(
            fp_tachi.runtime_family,
            RuntimeFamily::JvmDexApk,
            "apk family"
        );
        assert_eq!(fp_tachi.adapter, EcosystemAdapter::Tachiyomi, "apk adapter");

        let cs3_zip = build_stored_zip(&[
            (
                "manifest.json",
                br#"{"name":"Stream Plugin","version":1,"pluginClassName":"com.example.DemoPlugin"}"#,
            ),
            ("classes.dex", b"dex\n039\x00stub"),
        ]);
        let fp_cs3 = fingerprint_extension_payload(&cs3_zip, Some("demo.cs3"), None, "android")
            .expect("cs3 archive must fingerprint on android");
        assert_eq!(
            fp_cs3.runtime_family,
            RuntimeFamily::JvmDexApk,
            "cs3 family"
        );
        assert_eq!(fp_cs3.adapter, EcosystemAdapter::CloudStream, "cs3 adapter");

        let raw_dex = b"dex\n041\x00org.koitharu.kotatsu.demo";
        let fp_dex = fingerprint_extension_payload(raw_dex, Some("classes.dex"), None, "android")
            .expect("raw dex must fingerprint on android");
        assert_eq!(
            fp_dex.runtime_family,
            RuntimeFamily::JvmDexApk,
            "raw dex family"
        );
        assert_eq!(fp_dex.adapter, EcosystemAdapter::Kotatsu, "raw dex adapter");

        let apk_mihon = build_stored_zip(&[
            (
                "AndroidManifest.xml",
                b"\x03\x00\x08\x00app.mihon.extension",
            ),
            ("classes.dex", b"dex\n038\x00mihon"),
        ]);
        let fp_mihon = fingerprint_extension_payload(&apk_mihon, Some("m.apk"), None, "android")
            .expect("mihon apk must fingerprint on android");
        assert_eq!(fp_mihon.adapter, EcosystemAdapter::Mihon, "mihon adapter");

        let apk_aniyomi = build_stored_zip(&[
            (
                "AndroidManifest.xml",
                b"\x03\x00\x08\x00eu.kanade.tachiyomi.animeextension",
            ),
            ("classes.dex", b"dex\n038\x00ani"),
        ]);
        let fp_ani = fingerprint_extension_payload(&apk_aniyomi, Some("a.apk"), None, "android")
            .expect("aniyomi apk must fingerprint on android");
        assert_eq!(fp_ani.adapter, EcosystemAdapter::Aniyomi, "aniyomi adapter");

        let apk_ireader = build_stored_zip(&[
            ("AndroidManifest.xml", b"\x03\x00\x08\x00org.ireader.source"),
            ("classes.dex", b"dex\n038\x00ir"),
        ]);
        let fp_ir = fingerprint_extension_payload(&apk_ireader, Some("ir.apk"), None, "android")
            .expect("ireader apk must fingerprint on android");
        assert_eq!(fp_ir.adapter, EcosystemAdapter::IReader, "ireader adapter");

        // 2. WASM family (`.aix` and standalone `.wasm`)
        let aix_zip = build_stored_zip(&[
            (
                "Payload/source.json",
                br#"{"info":{"id":"en.sample","name":"Sample Wasm","version":2,"lang":"en"},"listings":[]}"#,
            ),
            ("Payload/main.wasm", b"\0asm\x01\x00\x00\x00"),
        ]);
        let fp_aix = fingerprint_extension_payload(&aix_zip, Some("sample.aix"), None, "windows")
            .expect("aix archive must fingerprint on windows");
        assert_eq!(fp_aix.runtime_family, RuntimeFamily::Wasm, "aix family");
        assert_eq!(fp_aix.adapter, EcosystemAdapter::Aidoku, "aix adapter");

        let fp_wasm = fingerprint_extension_payload(
            b"\0asm\x01\x00\x00\x00",
            Some("echo_source.wasm"),
            None,
            "windows",
        )
        .expect("standalone wasm must fingerprint");
        assert_eq!(fp_wasm.runtime_family, RuntimeFamily::Wasm, "wasm family");
        assert_eq!(fp_wasm.adapter, EcosystemAdapter::Echo, "wasm adapter");

        // 3. Lua family (`.lua`)
        let lua_src = b"-- @name Sample Lua\n-- @version 1.1.0\nreturn { id = 42, listings = {}, catalog = function(p) return {} end }";
        let fp_lua = fingerprint_extension_payload(lua_src, Some("sample.lua"), None, "windows")
            .expect("lua script must fingerprint");
        assert_eq!(
            fp_lua.runtime_family,
            RuntimeFamily::LuaScript,
            "lua family"
        );
        assert_eq!(fp_lua.adapter, EcosystemAdapter::Shosetsu, "lua adapter");
    }

    #[test]
    fn fingerprints_js_bundle_and_http_manifest_ecosystems() {
        // 1. JS / TS / Bundle family (`.stt`, standalone `.js`, JSON manifests)
        let stt_zip = build_stored_zip(&[
            (
                "stt.json",
                br#"{"id":"demo.stt","name":"Bundle Source","version":"1.0.0","runners":["main"]}"#,
            ),
            ("runner.js", b"export default { catalog() { return []; } };"),
        ]);
        let fp_stt = fingerprint_extension_payload(&stt_zip, Some("source.stt"), None, "windows")
            .expect("stt archive must fingerprint");
        assert_eq!(fp_stt.runtime_family, RuntimeFamily::JsBundle, "stt family");
        assert_eq!(fp_stt.adapter, EcosystemAdapter::Suwatte, "stt adapter");

        let seanime_json = br#"{"id":"ext.sea","name":"Seanime Demo","version":"1.2.0","type":"manga-provider","manifestURI":"https://example.com/m.json","payload":"export default { catalog() { return []; } };"}"#;
        let fp_sea = fingerprint_extension_payload(seanime_json, Some("ext.json"), None, "windows")
            .expect("inline js manifest must fingerprint");
        assert_eq!(
            fp_sea.runtime_family,
            RuntimeFamily::JsBundle,
            "inline js family"
        );
        assert_eq!(
            fp_sea.adapter,
            EcosystemAdapter::Seanime,
            "inline js adapter"
        );

        let sora_json = br#"{"sourceName":"Sora Demo","version":"1.0.0","scriptUrl":"https://example.com/s.js","asyncJS":true}"#;
        let fp_sora = fingerprint_extension_payload(sora_json, Some("sora.json"), None, "windows")
            .expect("scriptUrl manifest must fingerprint");
        assert_eq!(
            fp_sora.runtime_family,
            RuntimeFamily::JsBundle,
            "sora family"
        );
        assert_eq!(fp_sora.adapter, EcosystemAdapter::Sora, "sora adapter");

        let js_manifest_cases: &[(&str, &[u8], EcosystemAdapter)] = &[
            (
                "lnreader",
                br#"{"pluginId":"ln.demo","name":"LN Demo","version":"1.0.0","site":"https://example.com","script":"index.js"}"#,
                EcosystemAdapter::LnReader,
            ),
            (
                "paperback",
                br#"{"id":"pb.demo","name":"PB Demo","version":"1.0.0","websiteBaseURL":"https://example.com"}"#,
                EcosystemAdapter::Paperback,
            ),
            (
                "hayase",
                br#"{"id":"hy.demo","name":"HY Demo","version":"1.0.0","extensionType":"manga","entry":"main.js"}"#,
                EcosystemAdapter::Hayase,
            ),
            (
                "mangayomi",
                br#"{"id":"my.demo","name":"MY Demo","version":"1.0.0","itemType":0,"sourceCodeUrl":"https://example.com/m.js"}"#,
                EcosystemAdapter::Mangayomi,
            ),
            (
                "tsundoku",
                br#"{"id":"ts.demo","name":"TS Demo","version":"1.0.0","providerType":"manga","entry":"index.js"}"#,
                EcosystemAdapter::Tsundoku,
            ),
            (
                "mana",
                br#"{"id":"mn.demo","name":"MN Demo","version":"1.0.0","sourceApi":"v1","entry":"index.js"}"#,
                EcosystemAdapter::Mana,
            ),
        ];
        for (label, raw, expected_adapter) in js_manifest_cases {
            let fp = fingerprint_extension_payload(raw, Some("manifest.json"), None, "windows")
                .expect("js ecosystem manifest must fingerprint");
            assert_eq!(
                fp.runtime_family,
                RuntimeFamily::JsBundle,
                "{label} must route to JsBundle"
            );
            assert_eq!(fp.adapter, *expected_adapter, "{label} adapter mismatch");
        }
    }

    #[test]
    fn fingerprints_http_manifest_ecosystems() {
        // HTTP Manifest family (Stremio & Nuvio)
        let stremio_manifest = br#"{"id":"org.example.addon","version":"1.0.0","name":"Addon Feed","resources":["catalog","meta","stream"],"types":["manga"],"catalogs":[{"type":"manga","id":"top"}]}"#;
        let fp_stremio = fingerprint_extension_payload(
            stremio_manifest,
            Some("manifest.json"),
            Some("https://addon.example.com/manifest.json"),
            "windows",
        )
        .expect("http manifest must fingerprint");
        assert_eq!(
            fp_stremio.runtime_family,
            RuntimeFamily::HttpManifest,
            "http manifest family"
        );
        assert_eq!(
            fp_stremio.adapter,
            EcosystemAdapter::Stremio,
            "http manifest adapter"
        );

        let nuvio_manifest = br#"{"id":"org.example.nuvio","version":"2.0.0","name":"Nuvio Feed","nuvio":true,"endpoints":{"catalog":"https://api.example.com/cat.json"}}"#;
        let fp_nuvio =
            fingerprint_extension_payload(nuvio_manifest, Some("manifest.json"), None, "windows")
                .expect("nuvio manifest must fingerprint");
        assert_eq!(
            fp_nuvio.runtime_family,
            RuntimeFamily::HttpManifest,
            "nuvio family"
        );
        assert_eq!(fp_nuvio.adapter, EcosystemAdapter::Nuvio, "nuvio adapter");
    }

    #[test]
    fn rejects_android_apk_package_on_windows_and_accepts_on_android() {
        let apk_zip = build_stored_zip(&[
            ("AndroidManifest.xml", b"\x03\x00\x08\x00fake-axml"),
            ("classes.dex", b"dex\n035\x00"),
        ]);

        let err = fingerprint_extension_payload(&apk_zip, Some("source.apk"), None, "windows")
            .expect_err("android dex package must be rejected on Windows");
        assert!(
            matches!(err, ExtensionError::UnsupportedHostOs { .. }),
            "expected UnsupportedHostOs on Windows, got: {err:?}"
        );

        let ok = fingerprint_extension_payload(&apk_zip, Some("source.apk"), None, "android")
            .expect("android dex package must be accepted on Android");
        assert_eq!(
            ok.runtime_family.as_runtime_kind(),
            RUNTIME_ANDROID_APK_DEX,
            "android package must preserve android_apk_dex runtime kind"
        );
    }

    #[test]
    fn rejects_invalid_payloads_and_never_leaks_ecosystem_brand_names_in_errors() {
        let comic_zip = build_stored_zip(&[("001.jpg", &[0xFF, 0xD8, 0xFF, 0xE0])]);
        let traversal_zip = build_stored_zip(&[("../evil.json", b"{}")]);
        let drive_zip = build_stored_zip(&[("C:/evil.json", b"{}")]);
        let bad_dex_zip = build_stored_zip(&[("classes.dex", b"not-a-dex-header")]);

        let cases: &[(&str, &[u8], Option<&str>)] = &[
            ("empty", b"", Some("empty.json")),
            (
                "png image",
                &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00],
                Some("fake.zip"),
            ),
            ("pdf file", b"%PDF-1.7\n1 0 obj", Some("doc.pdf")),
            ("windows pe", b"MZ\x90\x00\x03\x00\x00\x00", Some("app.exe")),
            (
                "html page",
                b"<html><body>404</body></html>",
                Some("manifest.json"),
            ),
            (
                "plain text",
                b"hello world just some notes",
                Some("notes.txt"),
            ),
            (
                "random json",
                b"{\"foo\": 123, \"bar\": true}",
                Some("bad.json"),
            ),
            ("corrupted zip", b"PK\x03\x04truncated", Some("broken.zip")),
            ("comic cbz zip", &comic_zip, Some("chapter1.cbz")),
            ("zip slip path", &traversal_zip, Some("unsafe.zip")),
            ("drive letter zip path", &drive_zip, Some("drive.zip")),
            ("corrupted dex inside zip", &bad_dex_zip, Some("bad.apk")),
            (
                "non-module js",
                b"just some prose without exports",
                Some("bad.js"),
            ),
        ];

        let forbidden_brands = [
            "tachiyomi",
            "mihon",
            "aniyomi",
            "cloudstream",
            "ireader",
            "kotatsu",
            "aidoku",
            "lnreader",
            "paperback",
            "suwatte",
            "hayase",
            "mangayomi",
            "seanime",
            "tsundoku",
            "shosetsu",
            "stremio",
            "nuvio",
        ];

        for (label, payload, fname) in cases {
            let err = fingerprint_extension_payload(payload, *fname, None, "windows")
                .expect_err("invalid extension payload must be rejected");
            assert!(
                matches!(err, ExtensionError::InvalidOrUnsupported { .. }),
                "case '{label}' must fail with InvalidOrUnsupported, got: {err:?}"
            );
            let serialized = serde_json::to_string(&err)
                .expect("ExtensionError must serialize")
                .to_ascii_lowercase();
            for brand in forbidden_brands {
                assert!(
                    !serialized.contains(brand),
                    "user-facing error for '{label}' must never leak brand '{brand}': {serialized}"
                );
            }
        }
    }

    #[test]
    fn staging_temp_dir_purges_all_artifacts_on_validation_failure() {
        let unique = format!(
            "rtmaga_ext_stage_test_{}_{}",
            std::process::id(),
            now_unix_secs()
        );
        let root = std::env::temp_dir().join(unique);
        std::fs::create_dir_all(&root).expect("create test root");

        let staged_path: PathBuf;
        {
            let guard = StagingTempDir::create_under(&root).expect("create staging dir");
            staged_path = guard.path().to_path_buf();
            let file_path = guard
                .write_staged_file("bad.png", &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
                .expect("write staged artifact");
            assert!(file_path.is_file(), "staged file should exist before drop");

            let res = fingerprint_extension_payload(
                &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
                Some("bad.png"),
                None,
                "windows",
            );
            assert!(res.is_err(), "PNG payload must fail validation");
            // Early return / drop triggers RAII cleanup automatically.
        }

        assert!(
            !staged_path.exists(),
            "RAII StagingTempDir must purge staged workspace on failure"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn executes_http_manifest_provider_end_to_end_offline() {
        let manifest = r#"{
            "id": "org.example.feed",
            "name": "Offline Feed",
            "version": "1.0.0",
            "resources": ["catalog", "meta", "stream"],
            "types": ["manga"],
            "catalogs": [{ "type": "manga", "id": "featured" }]
        }"#;

        let transport = MockHttpTransport::new(&[
            (
                "https://feed.example.com/catalog/manga/featured.json",
                r#"{"metas":[{"id":"m1","name":"Starlight Chronicle","poster":"https://cdn.example.com/c1.jpg","genres":["Action"],"ageRating":"13+","scanlationGroup":"Official"}]}"#,
            ),
            (
                "https://feed.example.com/catalog/manga/featured/search=star.json",
                r#"{"metas":[{"id":"m1","name":"Starlight Chronicle"}]}"#,
            ),
            (
                "https://feed.example.com/meta/manga/m1.json",
                r#"{"meta":{"id":"m1","name":"Starlight Chronicle","author":"A. Author","ageRating":"13+","scanlationGroup":"Official Imprint","videos":[{"id":"ch1","title":"Chapter 1","number":1,"accessState":"free"},{"id":"ch2","title":"Chapter 2","number":2,"accessState":"wait_free","waitFreeAt":"2026-12-02T00:00:00Z"},{"id":"ch3","title":"Chapter 3","number":3,"locked":true}]}}"#,
            ),
            (
                "https://feed.example.com/stream/manga/ch1.json",
                r#"{"pages":[{"url":"https://cdn.example.com/p1.webp","referer":"https://feed.example.com/"}]}"#,
            ),
        ]);

        let provider = HttpManifestProvider::from_manifest_json(
            manifest,
            Some("https://feed.example.com/manifest.json"),
            transport,
        )
        .expect("construct HTTP manifest provider");

        let cat = provider.catalog(1).await.expect("catalog call");
        assert_eq!(cat.items.len(), 1, "catalog must return 1 item");
        assert_eq!(cat.items[0].title, "Starlight Chronicle", "catalog title");
        assert_eq!(
            cat.items[0].age_rating.as_deref(),
            Some("13+"),
            "age rating"
        );

        let found = provider.search("star", 1).await.expect("search call");
        assert_eq!(found.items.len(), 1, "search must match 1 item");

        let details = provider.manga_details("m1").await.expect("details call");
        assert_eq!(
            details.scanlation_group.as_deref(),
            Some("Official Imprint"),
            "scanlation group must propagate"
        );
        assert_eq!(
            details.age_rating.as_deref(),
            Some("13+"),
            "details age rating"
        );

        let chapters = provider.chapters("m1").await.expect("chapters call");
        assert_eq!(chapters.len(), 3, "must parse all 3 chapters");
        assert_eq!(
            chapters[0].access_state,
            ChapterAccessState::Free,
            "ch1 free"
        );
        assert_eq!(
            chapters[1].access_state,
            ChapterAccessState::WaitFree,
            "ch2 wait_free"
        );
        assert_eq!(
            chapters[2].access_state,
            ChapterAccessState::Locked,
            "ch3 locked"
        );

        let pages = provider.pages("ch1").await.expect("pages call");
        assert_eq!(pages.len(), 1, "must resolve 1 page");
        assert_eq!(pages[0].url, "https://cdn.example.com/p1.webp", "page url");
    }

    #[tokio::test]
    async fn executes_sandboxed_wasm_provider_and_stops_infinite_loops() {
        let wasm_bytes = build_synthetic_wasm_provider_module(
            r#"{"items":[{"id":"w1","title":"Wasm Tale","coverUrl":"https://cdn.example.com/w.png"}],"hasNext":false}"#,
            r#"{"id":"w1","title":"Wasm Tale","ageRating":"safe","scanlationGroup":"Wasm Group"}"#,
            r#"[{"id":"wch1","name":"Episode 1","number":1,"accessState":"wait_free","waitFreeAt":"2h"}]"#,
            r#"["https://cdn.example.com/w1.jpg","https://cdn.example.com/w2.jpg"]"#,
        );
        let provider =
            WasmSourceProvider::from_wasm_bytes(&wasm_bytes, None, MockHttpTransport::new(&[]))
                .expect("compile synthetic wasm provider");

        let cat = provider.catalog(1).await.expect("wasm catalog");
        assert_eq!(cat.items[0].title, "Wasm Tale", "wasm catalog title");

        let details = provider.manga_details("w1").await.expect("wasm details");
        assert_eq!(
            details.age_rating.as_deref(),
            Some("safe"),
            "wasm age rating"
        );
        assert_eq!(
            details.scanlation_group.as_deref(),
            Some("Wasm Group"),
            "wasm scanlation group"
        );

        let chapters = provider.chapters("w1").await.expect("wasm chapters");
        assert_eq!(
            chapters[0].access_state,
            ChapterAccessState::WaitFree,
            "wasm chapter access state"
        );

        let pages = provider.pages("wch1").await.expect("wasm pages");
        assert_eq!(pages.len(), 2, "wasm page count");

        // Verify fuel limiter terminates infinite loops deterministically.
        let loop_wasm = build_infinite_loop_wasm_module();
        let rogue =
            WasmSourceProvider::from_wasm_bytes(&loop_wasm, None, MockHttpTransport::new(&[]))
                .expect("compile loop wasm");
        let err = rogue
            .catalog(1)
            .await
            .expect_err("infinite loop wasm must trap on fuel exhaustion");
        assert!(
            matches!(err, ExtensionError::InvalidOrUnsupported { .. }),
            "fuel exhaustion must return structured InvalidOrUnsupported error, got: {err:?}"
        );
    }

    #[tokio::test]
    async fn executes_sandboxed_js_provider_with_http_bridge_and_loop_limit() {
        let script = r#"
            export default {
              catalog(page) {
                const raw = rtmagaHttpGet("https://api.example.com/list?p=" + page);
                return JSON.parse(raw);
              },
              search(query, page) {
                return { items: [{ id: "js-1", title: "Found " + query, ageRating: "16+" }], hasNext: false };
              },
              mangaDetails(id) {
                return { id: id, title: "JS Series", ageRating: "16+", scanlationGroup: "JS Scans" };
              },
              chapters(id) {
                return [{ id: "jch-1", name: "Ch. 1", number: 1, accessState: "locked" }];
              },
              pages(id) {
                return [{ url: "https://cdn.example.com/js-p1.png", referer: "https://api.example.com/" }];
              }
            };
        "#;

        let transport = MockHttpTransport::new(&[(
            "https://api.example.com/list?p=1",
            r#"{"items":[{"id":"js-1","title":"JS Catalog Title"}],"hasNext":true}"#,
        )]);
        let provider = JsSourceProvider::from_script(script, None, transport);

        let cat = provider.catalog(1).await.expect("js catalog");
        assert_eq!(
            cat.items[0].title, "JS Catalog Title",
            "js catalog via host http bridge"
        );
        assert!(cat.has_next, "js catalog has_next");

        let found = provider.search("blade", 1).await.expect("js search");
        assert_eq!(found.items[0].title, "Found blade", "js search query");

        let details = provider.manga_details("js-1").await.expect("js details");
        assert_eq!(
            details.age_rating.as_deref(),
            Some("16+"),
            "js details age rating"
        );
        assert_eq!(
            details.scanlation_group.as_deref(),
            Some("JS Scans"),
            "js details scanlation group"
        );

        let chapters = provider.chapters("js-1").await.expect("js chapters");
        assert_eq!(
            chapters[0].access_state,
            ChapterAccessState::Locked,
            "js locked chapter"
        );

        let pages = provider.pages("jch-1").await.expect("js pages");
        assert_eq!(
            pages[0].url, "https://cdn.example.com/js-p1.png",
            "js page url"
        );

        // Verify loop iteration limit halts infinite JS loops cleanly.
        let rogue = JsSourceProvider::from_script(
            "export default { catalog() { while (true) {} } };",
            None,
            MockHttpTransport::new(&[]),
        );
        let err = rogue
            .catalog(1)
            .await
            .expect_err("infinite loop JS must be stopped by RuntimeLimits");
        assert!(
            matches!(err, ExtensionError::InvalidOrUnsupported { .. }),
            "JS loop limit must fail cleanly, got: {err:?}"
        );
    }

    #[tokio::test]
    async fn executes_sandboxed_lua_provider_with_http_bridge_and_fuel_limit() {
        let script = r#"
            return {
              catalog = function(page)
                local raw = http_get("https://lua.example.com/catalog?p=" .. tostring(page))
                return json_decode(raw)
              end,
              search = function(query, page)
                return {
                  items = {
                    { id = "lua-1", title = "Lua " .. query }
                  },
                  hasNext = false
                }
              end,
              manga_details = function(id)
                return {
                  id = id,
                  title = "Lua Chronicle",
                  ageRating = "safe",
                  scanlationGroup = "Lua Guild"
                }
              end,
              chapters = function(id)
                return {
                  { id = "lch-1", name = "Chapter 1", number = 1, accessState = "free" },
                  { id = "lch-2", name = "Chapter 2", number = 2, accessState = "wait_free" }
                }
              end,
              pages = function(id)
                return { "https://cdn.example.com/lua-1.webp", "https://cdn.example.com/lua-2.webp" }
              end
            }
        "#;

        let transport = MockHttpTransport::new(&[(
            "https://lua.example.com/catalog?p=1",
            r#"{"items":[{"id":"lua-1","title":"Lua Chronicle"}],"hasNext":false}"#,
        )]);
        let provider = LuaSourceProvider::from_script(script, None, transport);

        let cat = provider.catalog(1).await.expect("lua catalog");
        assert_eq!(cat.items[0].title, "Lua Chronicle", "lua catalog title");

        let found = provider.search("moon", 1).await.expect("lua search");
        assert_eq!(found.items[0].title, "Lua moon", "lua search title");

        let details = provider.manga_details("lua-1").await.expect("lua details");
        assert_eq!(
            details.age_rating.as_deref(),
            Some("safe"),
            "lua age rating"
        );
        assert_eq!(
            details.scanlation_group.as_deref(),
            Some("Lua Guild"),
            "lua scanlation group"
        );

        let chapters = provider.chapters("lua-1").await.expect("lua chapters");
        assert_eq!(chapters.len(), 2, "lua chapter count");
        assert_eq!(
            chapters[1].access_state,
            ChapterAccessState::WaitFree,
            "lua chapter 2 wait_free"
        );

        let pages = provider.pages("lch-1").await.expect("lua pages");
        assert_eq!(pages.len(), 2, "lua pages count");

        // Verify fuel budget stops infinite Lua loops cleanly.
        let rogue = LuaSourceProvider::from_script(
            "return { catalog = function() while true do end end }",
            None,
            MockHttpTransport::new(&[]),
        );
        let err = rogue
            .catalog(1)
            .await
            .expect_err("infinite loop Lua must stop on fuel budget");
        assert!(
            matches!(err, ExtensionError::InvalidOrUnsupported { .. }),
            "Lua fuel exhaustion must return structured error, got: {err:?}"
        );
    }

    #[tokio::test]
    async fn runtime_pool_loads_lazily_and_unloads_idle_runtimes() {
        let pool_root = std::env::temp_dir().join(format!(
            "rtmaga_pool_test_{}_{}",
            std::process::id(),
            now_unix_secs()
        ));
        let pool = ExtensionRuntimePool::new(&pool_root);
        assert_eq!(
            pool.loaded_count(),
            0,
            "pool must start completely empty with zero eager runtimes"
        );

        let row = InstalledExtensionRow {
            id: 77,
            repo_id: None,
            name: "Inline Manifest".to_owned(),
            version: "1.0.0".to_owned(),
            language: "en".to_owned(),
            source_url: None,
            package_path: None,
            runtime_kind: RUNTIME_DECLARATIVE_JSON.to_owned(),
            manifest_json: r#"{"id":"inline.1","name":"Inline Manifest","version":"1.0.0","items":[{"id":"t1","title":"Lazy Title"}]}"#.to_owned(),
            enabled: 1,
            installed_at: 1_700_000_000,
        };

        let provider = pool
            .get_or_load_with_transport(&row, None, MockHttpTransport::new(&[]))
            .await
            .expect("lazy load must succeed");
        assert_eq!(pool.loaded_count(), 1, "runtime should now be warm");

        let cat = provider
            .catalog(1)
            .await
            .expect("inline catalog must succeed");
        assert_eq!(cat.items[0].title, "Lazy Title", "inline catalog title");

        let evicted = pool.unload_idle_runtimes(Duration::ZERO, None).await;
        assert_eq!(evicted, 1, "idle runtime must be evicted when max_idle=0");
        assert_eq!(
            pool.loaded_count(),
            0,
            "pool should be empty after eviction"
        );

        let _ = std::fs::remove_dir_all(&pool_root);
    }

    async fn build_lifecycle_test_state(root: &Path) -> Arc<AppState> {
        let db = crate::repo::Database::open_in_memory()
            .await
            .expect("open in-memory db");
        let profiles = crate::repo::site_profiles::SqliteProfileStore::new(db.clone());
        let http = mangacore::HttpClient::new().expect("init http client");
        let registry = mangacore::Registry::with_adaptive(
            http,
            Arc::new(profiles.clone()),
            Arc::new(mangacore::NoopTier3Backend),
        );
        let images = crate::cache::ImageCache::new(root.join("cache").join("img"), db.clone())
            .await
            .expect("init image cache");
        AppState::new(
            root.to_path_buf(),
            db,
            profiles,
            registry,
            images,
            crate::settings::Settings::default(),
            [0_u8; 32],
        )
    }

    #[tokio::test]
    async fn disable_and_remove_extension_immediately_unload_runtime_and_temp_cache() {
        let root = std::env::temp_dir().join(format!(
            "rtmaga_ext_lifecycle_{}_{}",
            std::process::id(),
            rand::random::<u64>()
        ));
        let state = build_lifecycle_test_state(&root).await;
        assert_eq!(
            state.ext_runtime.loaded_count(),
            0,
            "AppState must start with zero eagerly loaded extension runtimes"
        );

        let manifest = br#"{"id":"org.example.lifecycle","name":"Lifecycle Feed","version":"1.0.0","resources":["catalog"],"types":["manga"],"catalogs":[{"type":"manga","id":"top"}],"items":[{"id":"m1","title":"Lazy Manga"}]}"#;
        let encoded = base64::engine::general_purpose::STANDARD.encode(manifest);
        let installed =
            import_extension_from_file(&state, None, Some("manifest.json"), Some(&encoded))
                .await
                .expect("install inline declarative extension");
        assert_eq!(
            state.ext_runtime.loaded_count(),
            0,
            "installing an extension must not eagerly allocate its runtime"
        );

        let cat = extension_catalog(&state, None, installed.id, 1)
            .await
            .expect("first catalog query must lazily initialize runtime");
        assert_eq!(cat.items.len(), 1, "catalog must return 1 item");
        assert_eq!(state.ext_runtime.loaded_count(), 1, "runtime warm on query");

        let rt_tmp = root
            .join("extensions")
            .join(".tmp")
            .join(format!("rt_{}", installed.id));
        tokio::fs::create_dir_all(&rt_tmp)
            .await
            .expect("create per-runtime temp cache");
        tokio::fs::write(rt_tmp.join("scratch.bin"), b"cache")
            .await
            .expect("write runtime scratch file");

        let disabled = set_extension_enabled(&state, None, installed.id, false)
            .await
            .expect("disable extension");
        assert!(!disabled.enabled, "extension view must report disabled");
        assert_eq!(
            state.ext_runtime.loaded_count(),
            0,
            "disabling extension must immediately unload its runtime"
        );
        assert!(
            !rt_tmp.exists(),
            "disabling extension must immediately remove its temp cache directory"
        );

        let blocked = extension_catalog(&state, None, installed.id, 1)
            .await
            .expect_err("disabled extension must refuse queries");
        assert!(
            matches!(blocked, ExtensionError::InvalidOrUnsupported { .. }),
            "disabled extension query must return InvalidOrUnsupported, got: {blocked:?}"
        );

        let _ = set_extension_enabled(&state, None, installed.id, true)
            .await
            .expect("re-enable extension");
        let _ = extension_catalog(&state, None, installed.id, 1)
            .await
            .expect("re-enabled extension must lazily load again");
        assert_eq!(
            state.ext_runtime.loaded_count(),
            1,
            "re-enabled extension should be warm after query"
        );

        tokio::fs::create_dir_all(&rt_tmp)
            .await
            .expect("recreate per-runtime temp cache");
        remove_installed_extension(&state, None, installed.id)
            .await
            .expect("remove installed extension");
        assert_eq!(
            state.ext_runtime.loaded_count(),
            0,
            "removing extension must immediately unload its runtime"
        );
        assert!(
            !rt_tmp.exists(),
            "removing extension must immediately purge its temp cache directory"
        );
        assert!(
            list_installed_extensions(&state)
                .await
                .expect("list extensions")
                .is_empty(),
            "removed extension must be deleted from SQLite"
        );

        let _ = tokio::fs::remove_dir_all(&root).await;
    }
}
