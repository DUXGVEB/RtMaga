//! Automatic multi-ecosystem extension fingerprinting, strict structural validation, ZIP safety
//! inspection, and RAII staging-directory hygiene.
//!
//! All upstream ecosystem identifiers in [`EcosystemAdapter`] are **internal routing tags only**
//! and are never exposed in user-facing UI labels, DTOs, or error messages.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::DeflateDecoder;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::services::extensions::{
    ExtensionError, RUNTIME_ANDROID_APK_DEX, RUNTIME_DECLARATIVE_JSON, RUNTIME_JS_SCRIPT,
    RUNTIME_LUA_SCRIPT, RUNTIME_WASM_MODULE, check_host_os_compatibility,
};

/// Hard size ceiling for extension packages and repository indexes (32 MiB).
pub(crate) const MAX_EXTENSION_PACKAGE_BYTES: usize = 32 * 1024 * 1024;

/// Maximum single metadata/manifest/script entry read out of a ZIP container (2 MiB).
pub(crate) const MAX_ZIP_METADATA_ENTRY_BYTES: usize = 2 * 1024 * 1024;

/// Maximum ZIP central directory entries inspected before rejecting a suspicious archive.
const MAX_ZIP_ENTRIES: usize = 4096;

/// Maximum ZIP End-of-Central-Directory tail search window (`64 KiB + 22 bytes`).
const ZIP_EOCD_SEARCH_WINDOW: usize = 65_557;

/// Maximum allowed decompression expansion ratio before rejecting an archive as a zip bomb.
const MAX_ZIP_EXPANSION_RATIO: usize = 100;

/// Monotonic counter guaranteeing unique staging directory names even within the same millisecond.
static STAGE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Five canonical sandboxed runtime families supported by the extension engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub(crate) enum RuntimeFamily {
    /// Android JVM / DEX / APK bytecode extensions (Android-only native `DexClassLoader`).
    JvmDexApk,
    /// Cross-platform sandboxed WebAssembly modules (`wasmi`).
    Wasm,
    /// Cross-platform sandboxed JavaScript / TypeScript bundles (`boa_engine`).
    JsBundle,
    /// Cross-platform sandboxed pure-Rust Lua scripts (`piccolo`).
    LuaScript,
    /// Cross-platform pure-Rust HTTP JSON manifest addons & declarative definitions.
    HttpManifest,
}

impl RuntimeFamily {
    /// Maps this runtime family to the persisted SQLite `runtime_kind` identifier.
    #[must_use]
    pub(crate) const fn as_runtime_kind(self) -> &'static str {
        match self {
            Self::JvmDexApk => RUNTIME_ANDROID_APK_DEX,
            Self::Wasm => RUNTIME_WASM_MODULE,
            Self::JsBundle => RUNTIME_JS_SCRIPT,
            Self::LuaScript => RUNTIME_LUA_SCRIPT,
            Self::HttpManifest => RUNTIME_DECLARATIVE_JSON,
        }
    }

    /// Parses a persisted SQLite `runtime_kind` string back into a [`RuntimeFamily`].
    #[must_use]
    pub(crate) fn from_runtime_kind(raw: &str) -> Option<Self> {
        match raw {
            RUNTIME_ANDROID_APK_DEX => Some(Self::JvmDexApk),
            RUNTIME_WASM_MODULE => Some(Self::Wasm),
            RUNTIME_JS_SCRIPT => Some(Self::JsBundle),
            RUNTIME_LUA_SCRIPT => Some(Self::LuaScript),
            RUNTIME_DECLARATIVE_JSON => Some(Self::HttpManifest),
            _ => None,
        }
    }
}

/// Internal adapter routing classification covering all target extension ecosystems.
///
/// Strictly internal — never serialized to user-facing labels or UI error copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub(crate) enum EcosystemAdapter {
    // JVM / DEX / APK family
    Tachiyomi,
    Mihon,
    Aniyomi,
    CloudStream,
    IReader,
    Kotatsu,
    // WASM family
    Aidoku,
    Echo,
    // JS / TS / Bundle family
    LnReader,
    Paperback,
    Suwatte,
    Sora,
    Hayase,
    Mangayomi,
    Seanime,
    Tsundoku,
    Mana,
    // Lua family
    Shosetsu,
    // HTTP Manifest family
    Stremio,
    Nuvio,
    // Generic standards-compliant packages
    GenericApkDex,
    GenericWasm,
    GenericJs,
    GenericLua,
    GenericDeclarative,
}

impl EcosystemAdapter {
    /// Returns the runtime family that executes this internal adapter.
    #[must_use]
    pub(crate) const fn runtime_family(self) -> RuntimeFamily {
        match self {
            Self::Tachiyomi
            | Self::Mihon
            | Self::Aniyomi
            | Self::CloudStream
            | Self::IReader
            | Self::Kotatsu
            | Self::GenericApkDex => RuntimeFamily::JvmDexApk,
            Self::Aidoku | Self::Echo | Self::GenericWasm => RuntimeFamily::Wasm,
            Self::LnReader
            | Self::Paperback
            | Self::Suwatte
            | Self::Sora
            | Self::Hayase
            | Self::Mangayomi
            | Self::Seanime
            | Self::Tsundoku
            | Self::Mana
            | Self::GenericJs => RuntimeFamily::JsBundle,
            Self::Shosetsu | Self::GenericLua => RuntimeFamily::LuaScript,
            Self::Stremio | Self::Nuvio | Self::GenericDeclarative => RuntimeFamily::HttpManifest,
        }
    }

    /// Returns a compact internal routing code persisted inside internal manifest metadata only.
    #[must_use]
    pub(crate) const fn internal_route_code(self) -> &'static str {
        match self {
            Self::Tachiyomi => "dex_a",
            Self::Mihon => "dex_b",
            Self::Aniyomi => "dex_c",
            Self::CloudStream => "dex_d",
            Self::IReader => "dex_e",
            Self::Kotatsu => "dex_f",
            Self::GenericApkDex => "dex_g",
            Self::Aidoku => "wasm_a",
            Self::Echo => "wasm_b",
            Self::GenericWasm => "wasm_g",
            Self::LnReader => "js_a",
            Self::Paperback => "js_b",
            Self::Suwatte => "js_c",
            Self::Sora => "js_d",
            Self::Hayase => "js_e",
            Self::Mangayomi => "js_f",
            Self::Seanime => "js_g",
            Self::Tsundoku => "js_h",
            Self::Mana => "js_i",
            Self::GenericJs => "js_z",
            Self::Shosetsu => "lua_a",
            Self::GenericLua => "lua_g",
            Self::Stremio => "http_a",
            Self::Nuvio => "http_b",
            Self::GenericDeclarative => "http_g",
        }
    }
}

/// Validated metadata and runtime routing produced by fingerprinting a single extension package.
#[derive(Debug, Clone)]
pub(crate) struct FingerprintedExtension {
    /// Brand-agnostic display name of the extension.
    pub name: String,
    /// Version string.
    pub version: String,
    /// Language code (or `"all"`).
    pub language: String,
    /// Target sandboxed runtime family.
    pub runtime_family: RuntimeFamily,
    /// Internal ecosystem adapter route (never surfaced to UI).
    pub adapter: EcosystemAdapter,
    /// Safe file extension used when persisting the raw package on disk.
    pub storage_ext: &'static str,
    /// Normalized canonical manifest JSON persisted in SQLite.
    pub manifest_json: String,
    /// Whether raw package bytes must be persisted on disk for runtime loading.
    pub persist_raw_bytes: bool,
}

/// Single catalog entry parsed from an extension repository index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StoredRepoEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub language: String,
    pub package_url: Option<String>,
    pub runtime_kind: String,
}

/// Validated repository index summary produced by [`parse_and_validate_repo_index`].
#[derive(Debug, Clone)]
pub(crate) struct ParsedRepoIndex {
    pub name: String,
    pub format_family: &'static str,
    pub entries: Vec<StoredRepoEntry>,
}

/// Validated ZIP central-directory entry descriptor.
#[derive(Debug, Clone)]
pub(crate) struct ZipEntryHeader {
    /// Forward-slash normalized, zip-slip-checked relative entry path.
    pub name: String,
    /// Compression method (`0` = Stored, `8` = Deflate).
    pub method: u16,
    /// Byte offset of the local file header inside the ZIP buffer.
    pub local_header_offset: usize,
    /// Compressed payload length in bytes.
    pub compressed_size: usize,
    /// Declared uncompressed payload length in bytes.
    pub uncompressed_size: usize,
}

/// RAII staging directory that deletes itself automatically on drop unless cleaned up explicitly.
///
/// Guarantees zero leftover temporary files whenever extension validation, fingerprinting, host OS
/// verification, or database persistence fails.
#[derive(Debug)]
pub(crate) struct StagingTempDir {
    path: PathBuf,
    armed: bool,
}

impl StagingTempDir {
    /// Creates a unique staging directory under `<root>/.tmp/`.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::Internal`] if the staging directory cannot be created.
    pub(crate) fn create_under(root: &Path) -> Result<Self, ExtensionError> {
        let tmp_root = root.join(".tmp");
        std::fs::create_dir_all(&tmp_root).map_err(|e| ExtensionError::Internal {
            message: format!("failed to create extension staging directory: {e}"),
        })?;
        let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let stage_dir = tmp_root.join(format!("stage_{pid}_{seq}"));
        std::fs::create_dir_all(&stage_dir).map_err(|e| ExtensionError::Internal {
            message: format!("failed to create staging workspace: {e}"),
        })?;
        Ok(Self {
            path: stage_dir,
            armed: true,
        })
    }

    /// Returns the filesystem path of this staging directory.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a staged temporary file inside this directory.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::Internal`] if writing fails.
    pub(crate) fn write_staged_file(
        &self,
        name: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, ExtensionError> {
        let safe_name = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            .collect::<String>();
        let file_name = if safe_name.is_empty() {
            "payload.bin".to_owned()
        } else {
            safe_name
        };
        let target = self.path.join(file_name);
        std::fs::write(&target, bytes).map_err(|e| ExtensionError::Internal {
            message: format!("failed to write staged extension artifact: {e}"),
        })?;
        Ok(target)
    }

    /// Immediately removes this staging directory and disarms the `Drop` guard.
    pub(crate) fn cleanup_now(mut self) {
        self.armed = false;
        let _ = std::fs::remove_dir_all(&self.path);
    }

    /// Removes any stale `.tmp` staging workspaces left over from a previous unexpected crash.
    pub(crate) fn sweep_stale_temp_dirs(extensions_root: &Path) {
        let tmp_root = extensions_root.join(".tmp");
        if tmp_root.is_dir() {
            let _ = std::fs::remove_dir_all(&tmp_root);
        }
    }
}

impl Drop for StagingTempDir {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

/// Checks whether `bytes` begins with a valid Dalvik Executable (`dex\n035\0` .. `dex\n041\0`) header.
#[must_use]
pub(crate) fn is_valid_dex_magic(bytes: &[u8]) -> bool {
    if bytes.len() < 8 || &bytes[0..4] != b"dex\n" || bytes[7] != 0 {
        return false;
    }
    matches!(
        &bytes[4..7],
        b"035" | b"036" | b"037" | b"038" | b"039" | b"040" | b"041"
    )
}

/// Checks whether `bytes` begins with a valid WebAssembly v1 binary header (`\0asm\x01\x00\x00\x00`).
#[must_use]
pub(crate) fn is_valid_wasm_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && &bytes[0..8] == b"\0asm\x01\x00\x00\x00"
}

/// Checks whether `path_or_url` ends with one of `allowed` ASCII file extensions (ignoring query/fragment).
#[must_use]
pub(crate) fn has_file_ext(path_or_url: &str, allowed: &[&str]) -> bool {
    let trimmed = path_or_url.split(['?', '#']).next().unwrap_or(path_or_url);
    Path::new(trimmed)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            allowed
                .iter()
                .any(|target| ext.eq_ignore_ascii_case(target))
        })
}

fn build_raw_binary_fingerprint(
    bytes: &[u8],
    adapter: EcosystemAdapter,
    storage_ext: &'static str,
    default_label: &str,
    file_name: Option<&str>,
    source_url: Option<&str>,
) -> FingerprintedExtension {
    let runtime_family = adapter.runtime_family();
    let fallback_name = derive_fallback_name(file_name, source_url, default_label);
    let manifest_json = serde_json::json!({
        "name": fallback_name,
        "version": "1.0.0",
        "language": "all",
        "runtime": runtime_family.as_runtime_kind(),
        "route": adapter.internal_route_code(),
        "byteLength": bytes.len(),
    })
    .to_string();
    FingerprintedExtension {
        name: fallback_name,
        version: "1.0.0".to_owned(),
        language: "all".to_owned(),
        runtime_family,
        adapter,
        storage_ext,
        manifest_json,
        persist_raw_bytes: true,
    }
}

/// Validates and fingerprints raw extension package or manifest bytes across all 5 runtime families
/// and 19+ target ecosystems, enforcing host OS compatibility and strict rejection of invalid files.
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] for empty, oversized, corrupted, unsafe, or
/// non-extension payloads, or [`ExtensionError::UnsupportedHostOs`] when a valid package requires
/// a platform-specific runtime unavailable on `host_os`.
pub(crate) fn fingerprint_extension_payload(
    bytes: &[u8],
    file_name: Option<&str>,
    source_url: Option<&str>,
    host_os: &str,
) -> Result<FingerprintedExtension, ExtensionError> {
    if bytes.is_empty() {
        return Err(ExtensionError::invalid("Extension payload is empty.", None));
    }
    if bytes.len() > MAX_EXTENSION_PACKAGE_BYTES {
        return Err(ExtensionError::invalid(
            "Extension payload exceeds the maximum allowed size (32 MiB).",
            None,
        ));
    }
    if is_disallowed_binary_magic(bytes) {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported extension package.",
            Some("file binary signature is not a supported extension format".to_owned()),
        ));
    }

    if bytes.starts_with(b"\0asm") {
        if !is_valid_wasm_magic(bytes) {
            return Err(ExtensionError::invalid(
                "Invalid or corrupted WebAssembly extension binary.",
                None,
            ));
        }
        check_host_os_compatibility(RUNTIME_WASM_MODULE, host_os)?;
        let adapter = classify_wasm_binary(bytes, file_name, source_url);
        return Ok(build_raw_binary_fingerprint(
            bytes,
            adapter,
            "wasm",
            "Extension Module",
            file_name,
            source_url,
        ));
    }

    if bytes.starts_with(b"dex\n") {
        if !is_valid_dex_magic(bytes) {
            return Err(ExtensionError::invalid(
                "Invalid or corrupted bytecode extension package.",
                None,
            ));
        }
        check_host_os_compatibility(RUNTIME_ANDROID_APK_DEX, host_os)?;
        let adapter = classify_dex_bytes(bytes, file_name);
        return Ok(build_raw_binary_fingerprint(
            bytes,
            adapter,
            "dex",
            "Extension Package",
            file_name,
            source_url,
        ));
    }

    if bytes.starts_with(b"PK\x03\x04") {
        return inspect_zip_extension_archive(bytes, file_name, source_url, host_os);
    }

    let text = std::str::from_utf8(bytes).map_err(|_| {
        ExtensionError::invalid(
            "Invalid or unsupported extension package.",
            Some("unrecognized binary format".to_owned()),
        )
    })?;
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() || looks_like_markup(trimmed) {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported extension package.",
            Some("payload appears to be HTML or empty text".to_owned()),
        ));
    }

    if trimmed.starts_with('{') {
        return parse_json_manifest_text(
            trimmed,
            file_name,
            source_url,
            host_os,
            ManifestOrigin::Standalone,
        );
    }
    if trimmed.starts_with('[') {
        return Err(ExtensionError::invalid(
            "This payload looks like a repository index rather than a single extension. Add it as a Repository URL instead.",
            None,
        ));
    }

    inspect_standalone_script(trimmed, file_name, source_url, host_os)
}

const REPO_LIST_KEYS: &[&str] = &[
    "extensions",
    "plugins",
    "sources",
    "packages",
    "addons",
    "runners",
    "scripts",
    "modules",
    "items",
    "list",
];

fn extract_repo_root_items(
    root: &serde_json::Value,
) -> Result<(Option<String>, &[serde_json::Value]), ExtensionError> {
    match root {
        serde_json::Value::Array(arr) => Ok((None, arr.as_slice())),
        serde_json::Value::Object(map) => {
            let repo_name = extract_string_field(
                map,
                &["name", "repoName", "repositoryName", "listName", "title"],
            )
            .or_else(|| {
                map.get("meta")
                    .and_then(serde_json::Value::as_object)
                    .and_then(|meta| extract_string_field(meta, &["name", "title"]))
            });
            let arr = REPO_LIST_KEYS
                .iter()
                .find_map(|key| map.get(*key).and_then(serde_json::Value::as_array))
                .ok_or_else(|| {
                    ExtensionError::invalid(
                        "Invalid or unsupported repository index.",
                        Some(
                            "JSON object does not contain a recognized extension catalog list"
                                .to_owned(),
                        ),
                    )
                })?;
            Ok((repo_name, arr.as_slice()))
        }
        _ => Err(ExtensionError::invalid(
            "Invalid or unsupported repository index.",
            None,
        )),
    }
}

/// Validates and parses a repository index JSON payload structurally across all 5 runtime families.
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the payload is empty, HTML/markup, malformed
/// JSON, or does not contain recognizable extension catalog entries.
pub(crate) fn parse_and_validate_repo_index(
    bytes: &[u8],
    repo_url: &Url,
) -> Result<ParsedRepoIndex, ExtensionError> {
    if bytes.is_empty() {
        return Err(ExtensionError::invalid("Repository index is empty.", None));
    }
    if bytes.len() > MAX_EXTENSION_PACKAGE_BYTES {
        return Err(ExtensionError::invalid(
            "Repository index exceeds the maximum allowed size (32 MiB).",
            None,
        ));
    }

    let text = std::str::from_utf8(bytes).map_err(|_| {
        ExtensionError::invalid(
            "Invalid or unsupported repository index.",
            Some("payload is not valid UTF-8 JSON".to_owned()),
        )
    })?;
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() || looks_like_markup(trimmed) {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported repository index.",
            Some("endpoint returned HTML or markup instead of a repository JSON index".to_owned()),
        ));
    }

    let root: serde_json::Value = serde_json::from_str(trimmed).map_err(|_| {
        ExtensionError::invalid(
            "Malformed repository index JSON.",
            Some("JSON syntax error".to_owned()),
        )
    })?;
    let (raw_name, items) = extract_repo_root_items(&root)?;
    if items.is_empty() {
        return Err(ExtensionError::invalid(
            "Repository index contains no valid extensions.",
            None,
        ));
    }

    let entries: Vec<StoredRepoEntry> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| parse_repo_entry(item.as_object()?, repo_url, idx))
        .collect();
    if entries.is_empty() {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported repository index.",
            Some("no recognizable extension entries were found".to_owned()),
        ));
    }

    let format_family = classify_repo_format_family(&entries);
    let fallback_name = repo_url
        .host_str()
        .map_or_else(|| "Extension Repository".to_owned(), str::to_owned);
    Ok(ParsedRepoIndex {
        name: raw_name.unwrap_or(fallback_name),
        format_family,
        entries,
    })
}

const REPO_ENTRY_SIGNAL_KEYS: &[&str] = &[
    "version",
    "versionName",
    "apk",
    "pkg",
    "pkgName",
    "url",
    "downloadUrl",
    "download_url",
    "manifestUrl",
    "manifest_url",
    "manifestURI",
    "scriptUrl",
    "sourceCodeUrl",
    "pluginClassName",
    "file",
    "fileUrl",
    "file_url",
    "packageUrl",
    "package_url",
    "script",
    "wasm",
    "lang",
    "language",
    "languages",
    "sources",
    "code",
    "apiVersion",
    "manifestVersion",
    "itemType",
    "path",
];

const REPO_PACKAGE_REF_KEYS: &[&str] = &[
    "packageUrl",
    "package_url",
    "downloadUrl",
    "download_url",
    "manifestUrl",
    "manifest_url",
    "manifestURI",
    "sourceCodeUrl",
    "scriptUrl",
    "fileUrl",
    "file_url",
    "file",
    "apk",
    "path",
    "url",
];

fn parse_repo_entry(
    obj: &serde_json::Map<String, serde_json::Value>,
    repo_url: &Url,
    idx: usize,
) -> Option<StoredRepoEntry> {
    if !REPO_ENTRY_SIGNAL_KEYS
        .iter()
        .any(|key| obj.contains_key(*key))
    {
        return None;
    }

    let name = extract_string_field(
        obj,
        &[
            "name",
            "displayName",
            "sourceName",
            "title",
            "id",
            "pkg",
            "pkgName",
        ],
    )?;
    let id = extract_string_field(obj, &["id", "pkg", "pkgName", "slug", "internalName"])
        .unwrap_or_else(|| format!("entry-{}", idx.saturating_add(1)));
    let version = extract_string_field(obj, &["version", "versionName", "ver"])
        .or_else(|| {
            obj.get("version")
                .and_then(serde_json::Value::as_u64)
                .map(|v| v.to_string())
        })
        .unwrap_or_else(|| "1.0.0".to_owned());
    let language = extract_string_field(obj, &["lang", "language", "locale"])
        .or_else(|| {
            obj.get("languages")
                .and_then(serde_json::Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "all".to_owned());

    let raw_pkg_ref = extract_string_field(obj, REPO_PACKAGE_REF_KEYS);
    let field_kind = if obj
        .get("apk")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
    {
        PackageFieldKind::AndroidApk
    } else {
        PackageFieldKind::Generic
    };

    let package_url = raw_pkg_ref
        .as_deref()
        .and_then(|raw| {
            if field_kind == PackageFieldKind::AndroidApk
                && !raw.contains("://")
                && !raw.contains('/')
            {
                repo_url.join(&format!("apk/{raw}")).ok()
            } else {
                repo_url.join(raw).ok()
            }
        })
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(String::from);

    let runtime_kind = infer_entry_runtime_kind(obj, raw_pkg_ref.as_deref(), field_kind);
    Some(StoredRepoEntry {
        id,
        name,
        version,
        language,
        package_url,
        runtime_kind: runtime_kind.to_owned(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageFieldKind {
    Generic,
    AndroidApk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManifestOrigin {
    Standalone,
    Archive,
}

fn infer_entry_runtime_kind(
    obj: &serde_json::Map<String, serde_json::Value>,
    pkg_ref: Option<&str>,
    field_kind: PackageFieldKind,
) -> &'static str {
    if field_kind == PackageFieldKind::AndroidApk
        || obj.contains_key("pluginClassName")
        || obj.contains_key("pkgName") && obj.contains_key("apk")
    {
        return RUNTIME_ANDROID_APK_DEX;
    }
    if let Some(rt) = extract_string_field(obj, &["runtime", "runtimeKind", "platform"]) {
        let lower = rt.to_ascii_lowercase();
        if lower.contains("android") || lower.contains("apk") || lower.contains("dex") {
            return RUNTIME_ANDROID_APK_DEX;
        }
        if lower.contains("wasm") {
            return RUNTIME_WASM_MODULE;
        }
        if lower.contains("lua") {
            return RUNTIME_LUA_SCRIPT;
        }
        if lower.contains("js") || lower.contains("javascript") || lower.contains("ts") {
            return RUNTIME_JS_SCRIPT;
        }
    }
    if obj.contains_key("sourceCodeUrl")
        || obj.contains_key("scriptUrl")
        || obj.contains_key("manifestURI")
        || obj.contains_key("pluginId")
    {
        return RUNTIME_JS_SCRIPT;
    }
    if let Some(raw) = pkg_ref {
        if has_file_ext(raw, &["apk", "cs3", "dex"]) {
            return RUNTIME_ANDROID_APK_DEX;
        }
        if has_file_ext(raw, &["wasm", "aix"]) {
            return RUNTIME_WASM_MODULE;
        }
        if has_file_ext(raw, &["lua"]) {
            return RUNTIME_LUA_SCRIPT;
        }
        if has_file_ext(raw, &["js", "mjs", "cjs", "ts", "stt"]) {
            return RUNTIME_JS_SCRIPT;
        }
    }
    RUNTIME_DECLARATIVE_JSON
}

fn classify_repo_format_family(entries: &[StoredRepoEntry]) -> &'static str {
    if entries
        .iter()
        .all(|e| e.runtime_kind == RUNTIME_ANDROID_APK_DEX)
    {
        "apk_package_index"
    } else if entries
        .iter()
        .all(|e| e.runtime_kind == RUNTIME_WASM_MODULE)
    {
        "wasm_repo_index"
    } else if entries
        .iter()
        .all(|e| e.runtime_kind == RUNTIME_JS_SCRIPT || e.runtime_kind == RUNTIME_LUA_SCRIPT)
    {
        "script_repo_index"
    } else {
        "json_repo_index"
    }
}

fn is_disallowed_binary_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"%PDF-")
        || bytes.starts_with(b"MZ")
        || bytes.starts_with(b"\x7FELF")
        || bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCE])
        || bytes.starts_with(&[0xFE, 0xED, 0xFA, 0xCF])
        || bytes.starts_with(&[0xCE, 0xFA, 0xED, 0xFE])
        || bytes.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
        || bytes.starts_with(b"Rar!")
        || bytes.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C])
        || bytes.starts_with(b"SQLite format 3\0")
        || bytes.starts_with(b"OggS")
        || bytes.starts_with(b"fLaC")
        || bytes.starts_with(b"ID3")
        || (bytes.len() >= 12 && &bytes[4..8] == b"ftyp")
        || bytes.starts_with(&[0x1F, 0x8B])
}

fn looks_like_markup(trimmed: &str) -> bool {
    let prefix: String = trimmed
        .chars()
        .take(64)
        .collect::<String>()
        .to_ascii_lowercase();
    prefix.starts_with("<!doctype")
        || prefix.starts_with("<html")
        || prefix.starts_with("<head")
        || prefix.starts_with("<body")
        || prefix.starts_with("<?xml")
        || prefix.starts_with("<svg")
}

fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|win| win.eq_ignore_ascii_case(needle))
}

fn contains_utf16le_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len().saturating_mul(2) {
        return false;
    }
    let width = needle.len().saturating_mul(2);
    haystack.windows(width).any(|win| {
        needle.iter().enumerate().all(|(idx, &b)| {
            let lo = win[idx * 2];
            let hi = win[idx * 2 + 1];
            hi == 0 && lo.eq_ignore_ascii_case(&b)
        })
    })
}

fn matches_binary_marker(bytes: &[u8], marker: &[u8]) -> bool {
    contains_ascii_ci(bytes, marker) || contains_utf16le_ascii_ci(bytes, marker)
}

fn classify_dex_bytes(bytes: &[u8], file_name: Option<&str>) -> EcosystemAdapter {
    if file_name.is_some_and(|n| has_file_ext(n, &["cs3"]))
        || matches_binary_marker(bytes, b"cloudstream")
    {
        return EcosystemAdapter::CloudStream;
    }
    if matches_binary_marker(bytes, b"animeextension") || matches_binary_marker(bytes, b"aniyomi") {
        return EcosystemAdapter::Aniyomi;
    }
    if matches_binary_marker(bytes, b"ireader") {
        return EcosystemAdapter::IReader;
    }
    if matches_binary_marker(bytes, b"kotatsu") {
        return EcosystemAdapter::Kotatsu;
    }
    if matches_binary_marker(bytes, b"mihon") {
        return EcosystemAdapter::Mihon;
    }
    if matches_binary_marker(bytes, b"tachiyomi") {
        return EcosystemAdapter::Tachiyomi;
    }
    EcosystemAdapter::GenericApkDex
}

fn classify_wasm_binary(
    bytes: &[u8],
    file_name: Option<&str>,
    source_url: Option<&str>,
) -> EcosystemAdapter {
    let hint = file_name.or(source_url).unwrap_or("");
    if has_file_ext(hint, &["aix"]) || contains_ascii_ci(bytes, b"aidoku") {
        return EcosystemAdapter::Aidoku;
    }
    if contains_ascii_ci(bytes, b"echo") || hint.to_ascii_lowercase().contains("echo") {
        return EcosystemAdapter::Echo;
    }
    EcosystemAdapter::GenericWasm
}

const MANIFEST_STRUCTURAL_KEYS: &[&str] = &[
    "baseUrl",
    "base_url",
    "websiteBaseURL",
    "url",
    "endpoints",
    "rules",
    "selectors",
    "resources",
    "catalogs",
    "script",
    "scriptUrl",
    "sourceCode",
    "sourceCodeUrl",
    "payload",
    "manifestURI",
    "entry",
    "main",
    "manifestVersion",
    "apiVersion",
    "pluginClassName",
    "types",
    "sources",
    "apk",
    "pkg",
    "runtime",
    "runtimeKind",
    "info",
    "itemType",
    "runners",
    "providerType",
    "sourceApi",
    "extensionType",
];

fn validate_manifest_object(
    obj: &serde_json::Map<String, serde_json::Value>,
) -> Result<String, ExtensionError> {
    let has_repo_list = ["extensions", "plugins", "packages", "addons"]
        .iter()
        .any(|key| obj.get(*key).is_some_and(serde_json::Value::is_array));
    if has_repo_list
        && !obj.contains_key("baseUrl")
        && !obj.contains_key("selectors")
        && !obj.contains_key("resources")
        && !obj.contains_key("endpoints")
        && !obj.contains_key("payload")
    {
        return Err(ExtensionError::invalid(
            "This payload looks like a repository index rather than a single extension. Add it as a Repository URL instead.",
            None,
        ));
    }

    let info_obj = obj.get("info").and_then(serde_json::Value::as_object);
    let name = extract_string_field(obj, &["name", "displayName", "sourceName", "title", "id"])
        .or_else(|| info_obj.and_then(|i| extract_string_field(i, &["name", "id"])))
        .ok_or_else(|| {
            ExtensionError::invalid(
                "Malformed extension manifest.",
                Some("missing required name or id field".to_owned()),
            )
        })?;

    let has_structural = MANIFEST_STRUCTURAL_KEYS
        .iter()
        .any(|key| obj.contains_key(*key))
        || (obj.contains_key("version")
            && (obj.contains_key("id")
                || obj.contains_key("lang")
                || obj.contains_key("language")));

    if !has_structural {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported extension manifest.",
            Some("manifest is missing required extension structure".to_owned()),
        ));
    }

    Ok(name)
}

fn classify_js_manifest_adapter(
    obj: &serde_json::Map<String, serde_json::Value>,
    hint_lower: &str,
) -> Option<EcosystemAdapter> {
    if obj.contains_key("runners")
        || obj.contains_key("suwatte")
        || has_file_ext(hint_lower, &["stt"])
    {
        return Some(EcosystemAdapter::Suwatte);
    }
    if obj.contains_key("websiteBaseURL") || obj.contains_key("paperback") {
        return Some(EcosystemAdapter::Paperback);
    }
    if obj.contains_key("scriptUrl")
        || obj.contains_key("asyncJS")
        || obj.contains_key("streamAsyncJS")
    {
        return Some(EcosystemAdapter::Sora);
    }
    if obj.contains_key("itemType")
        || obj.contains_key("sourceCodeUrl")
        || obj.contains_key("sourceCodeLanguage")
        || obj.contains_key("pkgPath")
    {
        return Some(EcosystemAdapter::Mangayomi);
    }
    if obj.contains_key("manifestURI")
        || (obj.contains_key("payload")
            && extract_string_field(obj, &["type"]).is_some_and(|t| {
                t.contains("manga") || t.contains("provider") || t.contains("stream")
            }))
    {
        return Some(EcosystemAdapter::Seanime);
    }
    if obj.contains_key("hayase") || obj.contains_key("extensionType") {
        return Some(EcosystemAdapter::Hayase);
    }
    if obj.contains_key("pluginId") || obj.contains_key("site") && obj.contains_key("script") {
        return Some(EcosystemAdapter::LnReader);
    }
    if obj.contains_key("tsundoku") || obj.contains_key("providerType") {
        return Some(EcosystemAdapter::Tsundoku);
    }
    if obj.contains_key("mana") || obj.contains_key("manaVersion") || obj.contains_key("sourceApi")
    {
        return Some(EcosystemAdapter::Mana);
    }
    None
}

fn classify_manifest_adapter(
    obj: &serde_json::Map<String, serde_json::Value>,
    file_name: Option<&str>,
    source_url: Option<&str>,
) -> EcosystemAdapter {
    let hint_lower = file_name.or(source_url).unwrap_or("").to_ascii_lowercase();

    if obj.contains_key("pluginClassName") || has_file_ext(&hint_lower, &["cs3"]) {
        return EcosystemAdapter::CloudStream;
    }
    if let Some(apk) = obj.get("apk").and_then(serde_json::Value::as_str)
        && !apk.trim().is_empty()
    {
        let apk_lower = apk.to_ascii_lowercase();
        let pkg_lower = extract_string_field(obj, &["pkg", "pkgName", "id"])
            .unwrap_or_default()
            .to_ascii_lowercase();
        if apk_lower.contains("aniyomi") || pkg_lower.contains("animeextension") {
            return EcosystemAdapter::Aniyomi;
        }
        if apk_lower.contains("ireader") || pkg_lower.contains("ireader") {
            return EcosystemAdapter::IReader;
        }
        if apk_lower.contains("kotatsu") || pkg_lower.contains("kotatsu") {
            return EcosystemAdapter::Kotatsu;
        }
        if apk_lower.contains("mihon") || pkg_lower.contains("mihon") {
            return EcosystemAdapter::Mihon;
        }
        return EcosystemAdapter::Tachiyomi;
    }

    if obj
        .get("info")
        .and_then(serde_json::Value::as_object)
        .is_some_and(|info| info.contains_key("id") && info.contains_key("name"))
        && (has_file_ext(&hint_lower, &["aix"])
            || obj.contains_key("listings")
            || obj.contains_key("filters"))
    {
        return EcosystemAdapter::Aidoku;
    }
    if obj.contains_key("echoVersion")
        || extract_string_field(obj, &["runtime", "runtimeKind", "platform", "ecosystem"])
            .is_some_and(|s| s.to_ascii_lowercase().contains("echo"))
    {
        return EcosystemAdapter::Echo;
    }

    if obj.get("nuvio").is_some()
        || obj.contains_key("nuvioVersion")
        || extract_string_field(obj, &["protocol", "addonType", "provider"])
            .is_some_and(|s| s.to_ascii_lowercase().contains("nuvio"))
    {
        return EcosystemAdapter::Nuvio;
    }
    if obj
        .get("resources")
        .is_some_and(serde_json::Value::is_array)
        && obj.get("types").is_some_and(serde_json::Value::is_array)
    {
        return EcosystemAdapter::Stremio;
    }

    if let Some(js_adapter) = classify_js_manifest_adapter(obj, &hint_lower) {
        return js_adapter;
    }

    classify_generic_manifest_adapter(obj)
}

fn classify_generic_manifest_adapter(
    obj: &serde_json::Map<String, serde_json::Value>,
) -> EcosystemAdapter {
    if let Some(rt) = extract_string_field(obj, &["runtime", "runtimeKind", "platform"]) {
        let lower = rt.to_ascii_lowercase();
        if lower.contains("android") || lower.contains("apk") || lower.contains("dex") {
            return EcosystemAdapter::GenericApkDex;
        }
        if lower.contains("wasm") {
            return EcosystemAdapter::GenericWasm;
        }
        if lower.contains("lua") {
            return EcosystemAdapter::Shosetsu;
        }
        if lower.contains("js") || lower.contains("javascript") || lower.contains("ts") {
            return EcosystemAdapter::GenericJs;
        }
    }

    if let Some(entry) = extract_string_field(obj, &["entry", "main", "script", "file"]) {
        if has_file_ext(&entry, &["wasm", "aix"]) {
            return EcosystemAdapter::GenericWasm;
        }
        if has_file_ext(&entry, &["lua"]) {
            return EcosystemAdapter::Shosetsu;
        }
        if has_file_ext(&entry, &["js", "mjs", "cjs", "ts", "stt"]) {
            return EcosystemAdapter::GenericJs;
        }
        if has_file_ext(&entry, &["apk", "dex", "cs3"]) {
            return EcosystemAdapter::GenericApkDex;
        }
    }

    if obj.get("payload").is_some_and(serde_json::Value::is_string)
        || obj
            .get("sourceCode")
            .is_some_and(serde_json::Value::is_string)
    {
        return EcosystemAdapter::GenericJs;
    }

    EcosystemAdapter::GenericDeclarative
}

fn parse_json_manifest_text(
    trimmed: &str,
    file_name: Option<&str>,
    source_url: Option<&str>,
    host_os: &str,
    origin: ManifestOrigin,
) -> Result<FingerprintedExtension, ExtensionError> {
    let value: serde_json::Value = serde_json::from_str(trimmed).map_err(|_| {
        ExtensionError::invalid(
            "Malformed extension manifest JSON.",
            Some("JSON syntax error".to_owned()),
        )
    })?;

    let Some(obj) = value.as_object() else {
        return Err(ExtensionError::invalid(
            "Extension manifest must be a JSON object.",
            None,
        ));
    };

    let name = validate_manifest_object(obj)?;
    let info_obj = obj.get("info").and_then(serde_json::Value::as_object);

    let version = extract_string_field(obj, &["version", "versionName"])
        .or_else(|| info_obj.and_then(|i| extract_string_field(i, &["version"])))
        .or_else(|| {
            obj.get("version")
                .and_then(serde_json::Value::as_u64)
                .map(|v| v.to_string())
        })
        .or_else(|| {
            info_obj
                .and_then(|i| i.get("version"))
                .and_then(serde_json::Value::as_u64)
                .map(|v| v.to_string())
        })
        .unwrap_or_else(|| "1.0.0".to_owned());

    let language = extract_string_field(obj, &["lang", "language", "locale"])
        .or_else(|| info_obj.and_then(|i| extract_string_field(i, &["lang", "language"])))
        .or_else(|| {
            info_obj
                .and_then(|i| i.get("languages"))
                .and_then(serde_json::Value::as_array)
                .and_then(|arr| arr.first())
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "all".to_owned());

    let adapter = classify_manifest_adapter(obj, file_name, source_url);
    let runtime_family = adapter.runtime_family();
    check_host_os_compatibility(runtime_family.as_runtime_kind(), host_os)?;

    let clean_name = if name.trim().is_empty() {
        derive_fallback_name(file_name, source_url, "Extension")
    } else {
        name
    };
    let from_archive = origin == ManifestOrigin::Archive;

    Ok(FingerprintedExtension {
        name: clean_name,
        version,
        language,
        runtime_family,
        adapter,
        storage_ext: if from_archive { "zip" } else { "json" },
        manifest_json: value.to_string(),
        persist_raw_bytes: from_archive,
    })
}

fn classify_js_script(trimmed: &str, file_name: Option<&str>) -> EcosystemAdapter {
    let lower = trimmed.to_ascii_lowercase();
    let fname = file_name.unwrap_or("").to_ascii_lowercase();

    if has_file_ext(&fname, &["stt"])
        || lower.contains("suwatte")
        || lower.contains("contentsource")
    {
        return EcosystemAdapter::Suwatte;
    }
    if lower.contains("paperback") || lower.contains("paperback-extensions-common") {
        return EcosystemAdapter::Paperback;
    }
    if lower.contains("popularnovels") || lower.contains("parsenovel") || lower.contains("lnreader")
    {
        return EcosystemAdapter::LnReader;
    }
    if lower.contains("searchresults") && lower.contains("extractdetails") || lower.contains("sora")
    {
        return EcosystemAdapter::Sora;
    }
    if lower.contains("hayase") {
        return EcosystemAdapter::Hayase;
    }
    if lower.contains("mprovider") || lower.contains("mangayomi") {
        return EcosystemAdapter::Mangayomi;
    }
    if lower.contains("seanime") || lower.contains("registerprovider") {
        return EcosystemAdapter::Seanime;
    }
    if lower.contains("tsundoku") {
        return EcosystemAdapter::Tsundoku;
    }
    if lower.contains("mana") && lower.contains("source") {
        return EcosystemAdapter::Mana;
    }
    EcosystemAdapter::GenericJs
}

fn inspect_standalone_script(
    trimmed: &str,
    file_name: Option<&str>,
    source_url: Option<&str>,
    host_os: &str,
) -> Result<FingerprintedExtension, ExtensionError> {
    let hint = file_name.or(source_url).unwrap_or("");
    let is_lua = has_file_ext(hint, &["lua"]);
    let is_js = has_file_ext(hint, &["js", "mjs", "cjs", "ts"]);

    if !is_lua && !is_js {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported extension package.",
            Some("plain text files are not supported extension packages".to_owned()),
        ));
    }

    if is_lua {
        let looks_like_lua = trimmed.contains("return {")
            || trimmed.contains("return{")
            || trimmed.contains("function ")
            || trimmed.contains("local ");
        if !looks_like_lua {
            return Err(ExtensionError::invalid(
                "Invalid or unsupported script extension.",
                Some("script does not contain recognizable module syntax".to_owned()),
            ));
        }
        check_host_os_compatibility(RUNTIME_LUA_SCRIPT, host_os)?;
        let adapter = if trimmed.contains("listings")
            || trimmed.contains("parseNovel")
            || trimmed.contains("getPassage")
            || trimmed.contains("id =")
            || trimmed.contains("id=")
        {
            EcosystemAdapter::Shosetsu
        } else {
            EcosystemAdapter::GenericLua
        };
        let name = extract_script_meta(trimmed, &["@name", "name"])
            .unwrap_or_else(|| derive_fallback_name(file_name, source_url, "Script Extension"));
        let version = extract_script_meta(trimmed, &["@version", "version"])
            .unwrap_or_else(|| "1.0.0".to_owned());
        let language = extract_script_meta(trimmed, &["@lang", "@language", "lang"])
            .unwrap_or_else(|| "all".to_owned());
        let manifest_json = serde_json::json!({
            "name": name,
            "version": version,
            "language": language,
            "runtime": RUNTIME_LUA_SCRIPT,
            "route": adapter.internal_route_code(),
        })
        .to_string();
        return Ok(FingerprintedExtension {
            name,
            version,
            language,
            runtime_family: RuntimeFamily::LuaScript,
            adapter,
            storage_ext: "lua",
            manifest_json,
            persist_raw_bytes: true,
        });
    }

    let looks_like_js = trimmed.contains("module.exports")
        || trimmed.contains("export default")
        || trimmed.contains("export const")
        || trimmed.contains("export function")
        || trimmed.contains("exports.")
        || trimmed.contains("class ")
        || trimmed.contains("function catalog")
        || trimmed.contains("function search")
        || trimmed.contains("defineSource");
    if !looks_like_js {
        return Err(ExtensionError::invalid(
            "Invalid or unsupported script extension.",
            Some("script does not export a recognizable extension module".to_owned()),
        ));
    }
    check_host_os_compatibility(RUNTIME_JS_SCRIPT, host_os)?;
    let adapter = classify_js_script(trimmed, file_name);
    let name = extract_script_meta(trimmed, &["@name", "name"])
        .unwrap_or_else(|| derive_fallback_name(file_name, source_url, "Script Extension"));
    let version = extract_script_meta(trimmed, &["@version", "version"])
        .unwrap_or_else(|| "1.0.0".to_owned());
    let language = extract_script_meta(trimmed, &["@lang", "@language", "lang"])
        .unwrap_or_else(|| "all".to_owned());
    let manifest_json = serde_json::json!({
        "name": name,
        "version": version,
        "language": language,
        "runtime": RUNTIME_JS_SCRIPT,
        "route": adapter.internal_route_code(),
    })
    .to_string();

    Ok(FingerprintedExtension {
        name,
        version,
        language,
        runtime_family: RuntimeFamily::JsBundle,
        adapter,
        storage_ext: "js",
        manifest_json,
        persist_raw_bytes: true,
    })
}

fn extract_script_meta(script: &str, keys: &[&str]) -> Option<String> {
    for line in script.lines().take(60) {
        let trimmed = line.trim();
        for key in keys {
            if let Some(rest) = trimmed
                .strip_prefix("//")
                .or_else(|| trimmed.strip_prefix("--"))
                .map(str::trim)
                && let Some(val) = rest.strip_prefix(key)
            {
                let cleaned = val.trim_start_matches([':', '=', ' ']).trim();
                if !cleaned.is_empty() && cleaned.len() <= 80 {
                    return Some(cleaned.to_owned());
                }
            }
        }
    }
    None
}

fn build_synthetic_archive_package(
    file_name: Option<&str>,
    source_url: Option<&str>,
    adapter: EcosystemAdapter,
    storage_ext: &'static str,
    entry_count: usize,
) -> FingerprintedExtension {
    let runtime_family = adapter.runtime_family();
    let fallback_name = derive_fallback_name(file_name, source_url, "Extension Package");
    let manifest_json = serde_json::json!({
        "name": fallback_name,
        "version": "1.0.0",
        "language": "all",
        "runtime": runtime_family.as_runtime_kind(),
        "route": adapter.internal_route_code(),
        "entryCount": entry_count,
    })
    .to_string();
    FingerprintedExtension {
        name: fallback_name,
        version: "1.0.0".to_owned(),
        language: "all".to_owned(),
        runtime_family,
        adapter,
        storage_ext,
        manifest_json,
        persist_raw_bytes: true,
    }
}

struct ZipDexEntries<'a> {
    all_count: usize,
    dex_entry: Option<&'a ZipEntryHeader>,
    android_manifest_entry: Option<&'a ZipEntryHeader>,
    manifest_entry: Option<&'a ZipEntryHeader>,
}

fn inspect_zip_dex_archive(
    bytes: &[u8],
    zip_entries: &ZipDexEntries<'_>,
    file_name: Option<&str>,
    source_url: Option<&str>,
    host_os: &str,
) -> Result<FingerprintedExtension, ExtensionError> {
    let mut dex_adapter = EcosystemAdapter::GenericApkDex;
    if let Some(dex) = zip_entries.dex_entry {
        let dex_bytes = read_zip_entry_bytes(bytes, dex, MAX_EXTENSION_PACKAGE_BYTES)?;
        if !is_valid_dex_magic(&dex_bytes) {
            return Err(ExtensionError::invalid(
                "Archive contains an invalid bytecode module.",
                None,
            ));
        }
        dex_adapter = classify_dex_bytes(&dex_bytes, file_name);
    }
    if dex_adapter == EcosystemAdapter::GenericApkDex
        && let Some(axml) = zip_entries.android_manifest_entry
        && let Ok(axml_bytes) = read_zip_entry_bytes(bytes, axml, MAX_ZIP_METADATA_ENTRY_BYTES)
    {
        dex_adapter = classify_dex_bytes(&axml_bytes, file_name);
    }

    let mut name = derive_fallback_name(file_name, source_url, "Extension Package");
    let mut version = "1.0.0".to_owned();
    let mut language = "all".to_owned();
    if let Some(m_entry) = zip_entries.manifest_entry
        && let Ok(raw_manifest) = read_zip_entry_bytes(bytes, m_entry, MAX_ZIP_METADATA_ENTRY_BYTES)
        && let Ok(text) = std::str::from_utf8(&raw_manifest)
        && let Ok(val) =
            serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}').trim())
        && let Some(obj) = val.as_object()
    {
        if obj.contains_key("pluginClassName") {
            dex_adapter = EcosystemAdapter::CloudStream;
        }
        if let Some(n) = extract_string_field(obj, &["name", "displayName", "id"]) {
            name = n;
        }
        if let Some(v) = extract_string_field(obj, &["version", "versionName"]).or_else(|| {
            obj.get("version")
                .and_then(serde_json::Value::as_u64)
                .map(|n| n.to_string())
        }) {
            version = v;
        }
        if let Some(l) = extract_string_field(obj, &["lang", "language"]) {
            language = l;
        }
    }
    if dex_adapter == EcosystemAdapter::GenericApkDex
        && file_name.is_some_and(|n| has_file_ext(n, &["cs3"]))
    {
        dex_adapter = EcosystemAdapter::CloudStream;
    }
    if dex_adapter == EcosystemAdapter::GenericApkDex
        && zip_entries.android_manifest_entry.is_some()
    {
        dex_adapter = EcosystemAdapter::Tachiyomi;
    }

    check_host_os_compatibility(RUNTIME_ANDROID_APK_DEX, host_os)?;
    let storage_ext = if file_name.is_some_and(|n| has_file_ext(n, &["cs3"])) {
        "cs3"
    } else {
        "apk"
    };
    let manifest_json = serde_json::json!({
        "name": name,
        "version": version,
        "language": language,
        "runtime": RUNTIME_ANDROID_APK_DEX,
        "route": dex_adapter.internal_route_code(),
        "entryCount": zip_entries.all_count,
    })
    .to_string();
    Ok(FingerprintedExtension {
        name,
        version,
        language,
        runtime_family: RuntimeFamily::JvmDexApk,
        adapter: dex_adapter,
        storage_ext,
        manifest_json,
        persist_raw_bytes: true,
    })
}

struct ZipManifestOverlay {
    has_wasm: bool,
    wasm_adapter: EcosystemAdapter,
    has_lua: bool,
    has_js: bool,
}

fn inspect_zip_manifest_entry(
    bytes: &[u8],
    entry: &ZipEntryHeader,
    overlay: &ZipManifestOverlay,
    file_name: Option<&str>,
    source_url: Option<&str>,
    host_os: &str,
) -> Result<FingerprintedExtension, ExtensionError> {
    let raw_manifest = read_zip_entry_bytes(bytes, entry, MAX_ZIP_METADATA_ENTRY_BYTES)?;
    let manifest_str = std::str::from_utf8(&raw_manifest)
        .map_err(|_| ExtensionError::invalid("Archive manifest is not valid UTF-8 JSON.", None))?;
    let mut parsed = parse_json_manifest_text(
        manifest_str.trim_start_matches('\u{feff}').trim(),
        file_name,
        source_url,
        host_os,
        ManifestOrigin::Archive,
    )?;
    if overlay.has_wasm {
        parsed.runtime_family = RuntimeFamily::Wasm;
        if parsed.adapter.runtime_family() != RuntimeFamily::Wasm {
            parsed.adapter = overlay.wasm_adapter;
        }
        parsed.storage_ext = if file_name.is_some_and(|n| has_file_ext(n, &["aix"])) {
            "aix"
        } else {
            "zip"
        };
    } else if overlay.has_lua && parsed.runtime_family == RuntimeFamily::HttpManifest {
        parsed.runtime_family = RuntimeFamily::LuaScript;
        parsed.adapter = EcosystemAdapter::Shosetsu;
    } else if overlay.has_js && parsed.runtime_family == RuntimeFamily::HttpManifest {
        parsed.runtime_family = RuntimeFamily::JsBundle;
        if file_name.is_some_and(|n| has_file_ext(n, &["stt"])) {
            parsed.adapter = EcosystemAdapter::Suwatte;
            parsed.storage_ext = "stt";
        } else {
            parsed.adapter = EcosystemAdapter::GenericJs;
        }
    }
    check_host_os_compatibility(parsed.runtime_family.as_runtime_kind(), host_os)?;
    Ok(parsed)
}

fn inspect_zip_wasm_entry(
    bytes: &[u8],
    wasm: &ZipEntryHeader,
    file_name: Option<&str>,
    source_url: Option<&str>,
) -> Result<EcosystemAdapter, ExtensionError> {
    let wasm_bytes = read_zip_entry_bytes(bytes, wasm, MAX_EXTENSION_PACKAGE_BYTES)?;
    if !is_valid_wasm_magic(&wasm_bytes) {
        return Err(ExtensionError::invalid(
            "Archive contains an invalid WebAssembly module.",
            None,
        ));
    }
    if file_name.is_some_and(|n| has_file_ext(n, &["aix"]))
        || wasm.name.to_ascii_lowercase().starts_with("payload/")
    {
        Ok(EcosystemAdapter::Aidoku)
    } else {
        Ok(classify_wasm_binary(&wasm_bytes, file_name, source_url))
    }
}

fn inspect_zip_extension_archive(
    bytes: &[u8],
    file_name: Option<&str>,
    source_url: Option<&str>,
    host_os: &str,
) -> Result<FingerprintedExtension, ExtensionError> {
    let entries = parse_zip_central_directory(bytes)?;
    if entries.is_empty() {
        return Err(ExtensionError::invalid(
            "Archive is empty or does not contain a valid extension package.",
            None,
        ));
    }

    let dex_entry = entries.iter().find(|entry| {
        let lower = entry.name.to_ascii_lowercase();
        lower == "classes.dex" || lower.ends_with("/classes.dex") || has_file_ext(&lower, &["dex"])
    });
    let android_manifest_entry = entries.iter().find(|entry| {
        let lower = entry.name.to_ascii_lowercase();
        lower == "androidmanifest.xml" || lower.ends_with("/androidmanifest.xml")
    });
    let manifest_entry = entries.iter().find(|entry| {
        let lower = entry.name.to_ascii_lowercase();
        let base = lower.rsplit('/').next().unwrap_or(lower.as_str());
        matches!(
            base,
            "manifest.json"
                | "source.json"
                | "extension.json"
                | "plugin.json"
                | "package.json"
                | "stt.json"
        )
    });

    if dex_entry.is_some() || android_manifest_entry.is_some() {
        let zip_dex = ZipDexEntries {
            all_count: entries.len(),
            dex_entry,
            android_manifest_entry,
            manifest_entry,
        };
        return inspect_zip_dex_archive(bytes, &zip_dex, file_name, source_url, host_os);
    }

    let wasm_entry = entries
        .iter()
        .find(|entry| has_file_ext(&entry.name, &["wasm"]));
    let lua_entry = entries
        .iter()
        .find(|entry| has_file_ext(&entry.name, &["lua"]));
    let js_entry = entries
        .iter()
        .find(|entry| has_file_ext(&entry.name, &["js", "mjs", "cjs", "ts"]));

    let wasm_adapter = if let Some(wasm) = wasm_entry {
        inspect_zip_wasm_entry(bytes, wasm, file_name, source_url)?
    } else {
        EcosystemAdapter::GenericWasm
    };

    if let Some(entry) = manifest_entry {
        let overlay = ZipManifestOverlay {
            has_wasm: wasm_entry.is_some(),
            wasm_adapter,
            has_lua: lua_entry.is_some(),
            has_js: js_entry.is_some(),
        };
        return inspect_zip_manifest_entry(bytes, entry, &overlay, file_name, source_url, host_os);
    }

    if wasm_entry.is_some() {
        check_host_os_compatibility(RUNTIME_WASM_MODULE, host_os)?;
        let ext = if file_name.is_some_and(|n| has_file_ext(n, &["aix"])) {
            "aix"
        } else {
            "zip"
        };
        return Ok(build_synthetic_archive_package(
            file_name,
            source_url,
            wasm_adapter,
            ext,
            entries.len(),
        ));
    }

    if let Some(script_entry) = lua_entry.or(js_entry) {
        let raw_script = read_zip_entry_bytes(bytes, script_entry, MAX_ZIP_METADATA_ENTRY_BYTES)?;
        let script_str = std::str::from_utf8(&raw_script).map_err(|_| {
            ExtensionError::invalid("Archive script payload is not valid UTF-8.", None)
        })?;
        let mut parsed = inspect_standalone_script(
            script_str.trim_start_matches('\u{feff}').trim(),
            Some(&script_entry.name),
            source_url,
            host_os,
        )?;
        if file_name.is_some_and(|n| has_file_ext(n, &["stt"])) {
            parsed.adapter = EcosystemAdapter::Suwatte;
            parsed.storage_ext = "stt";
        } else {
            parsed.storage_ext = "zip";
        }
        return Ok(parsed);
    }

    Err(ExtensionError::invalid(
        "Invalid or unsupported extension archive.",
        Some("archive does not contain a recognized extension manifest or module".to_owned()),
    ))
}

/// Parses and strictly validates the ZIP central directory, rejecting corruption, encryption,
/// excessive entry counts, and path-traversal (`zip-slip`) names.
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the ZIP structure is invalid or unsafe.
pub(crate) fn parse_zip_central_directory(
    bytes: &[u8],
) -> Result<Vec<ZipEntryHeader>, ExtensionError> {
    if bytes.len() < 22 {
        return Err(ExtensionError::invalid(
            "Archive is truncated or corrupted.",
            None,
        ));
    }

    let search_start = bytes.len().saturating_sub(ZIP_EOCD_SEARCH_WINDOW);
    let tail = &bytes[search_start..];
    let eocd_rel = tail
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or_else(|| {
            ExtensionError::invalid(
                "Archive is corrupted or missing a valid ZIP directory.",
                None,
            )
        })?;

    let eocd_pos = search_start.saturating_add(eocd_rel);
    if eocd_pos.saturating_add(22) > bytes.len() {
        return Err(ExtensionError::invalid(
            "Archive directory header is truncated.",
            None,
        ));
    }

    let entry_count = usize::from(read_u16_le(bytes, eocd_pos + 10)?);
    if entry_count > MAX_ZIP_ENTRIES {
        return Err(ExtensionError::invalid(
            "Archive contains too many entries.",
            None,
        ));
    }
    let cd_size = usize::try_from(read_u32_le(bytes, eocd_pos + 12)?).unwrap_or(usize::MAX);
    let cd_offset = usize::try_from(read_u32_le(bytes, eocd_pos + 16)?).unwrap_or(usize::MAX);
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|end| *end <= eocd_pos && *end <= bytes.len())
        .ok_or_else(|| {
            ExtensionError::invalid("Archive central directory bounds are invalid.", None)
        })?;

    let mut entries = Vec::with_capacity(entry_count.min(256));
    let mut cursor = cd_offset;
    for _ in 0..entry_count {
        if cursor.saturating_add(46) > cd_end || &bytes[cursor..cursor + 4] != b"PK\x01\x02" {
            return Err(ExtensionError::invalid(
                "Archive central directory entry is corrupted.",
                None,
            ));
        }

        let flags = read_u16_le(bytes, cursor + 8)?;
        if (flags & 0x0001) != 0 {
            return Err(ExtensionError::invalid(
                "Encrypted archives are not supported.",
                None,
            ));
        }

        let method = read_u16_le(bytes, cursor + 10)?;
        let compressed_size =
            usize::try_from(read_u32_le(bytes, cursor + 20)?).unwrap_or(usize::MAX);
        let uncompressed_size =
            usize::try_from(read_u32_le(bytes, cursor + 24)?).unwrap_or(usize::MAX);
        let name_len = usize::from(read_u16_le(bytes, cursor + 28)?);
        let extra_len = usize::from(read_u16_le(bytes, cursor + 30)?);
        let comment_len = usize::from(read_u16_le(bytes, cursor + 32)?);
        let local_header_offset =
            usize::try_from(read_u32_le(bytes, cursor + 42)?).unwrap_or(usize::MAX);

        let name_start = cursor + 46;
        let name_end = name_start
            .checked_add(name_len)
            .filter(|end| *end <= cd_end)
            .ok_or_else(|| ExtensionError::invalid("Archive entry name is truncated.", None))?;
        let raw_name = &bytes[name_start..name_end];
        if raw_name.contains(&0) {
            return Err(ExtensionError::invalid(
                "Archive contains unsafe file paths.",
                None,
            ));
        }
        let name = String::from_utf8_lossy(raw_name).replace('\\', "/");

        if is_unsafe_zip_path(&name) {
            return Err(ExtensionError::invalid(
                "Archive contains unsafe file paths.",
                None,
            ));
        }

        entries.push(ZipEntryHeader {
            name,
            method,
            local_header_offset,
            compressed_size,
            uncompressed_size,
        });

        cursor = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .filter(|v| *v <= cd_end)
            .ok_or_else(|| {
                ExtensionError::invalid("Archive directory entry length overflow.", None)
            })?;
    }

    Ok(entries)
}

fn is_unsafe_zip_path(normalized_name: &str) -> bool {
    if normalized_name.starts_with('/') || normalized_name.contains(':') {
        return true;
    }
    normalized_name.split('/').any(|seg| seg == "..")
}

/// Safely reads and decompresses a single ZIP entry with hard size and expansion-ratio caps.
///
/// # Errors
///
/// Returns [`ExtensionError::InvalidOrUnsupported`] if the entry is corrupted, oversized, or
/// exceeds safe decompression bounds.
pub(crate) fn read_zip_entry_bytes(
    bytes: &[u8],
    entry: &ZipEntryHeader,
    max_bytes: usize,
) -> Result<Vec<u8>, ExtensionError> {
    if entry.uncompressed_size > max_bytes {
        return Err(ExtensionError::invalid(
            "Archive entry exceeds the maximum allowed size.",
            None,
        ));
    }

    let offset = entry.local_header_offset;
    if offset.saturating_add(30) > bytes.len() || &bytes[offset..offset + 4] != b"PK\x03\x04" {
        return Err(ExtensionError::invalid(
            "Archive local file header is corrupted.",
            None,
        ));
    }

    let name_len = usize::from(read_u16_le(bytes, offset + 26)?);
    let extra_len = usize::from(read_u16_le(bytes, offset + 28)?);
    let data_start = offset
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or_else(|| ExtensionError::invalid("Archive entry offset overflow.", None))?;
    let data_end = data_start
        .checked_add(entry.compressed_size)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| ExtensionError::invalid("Archive entry payload is truncated.", None))?;
    let compressed = &bytes[data_start..data_end];

    match entry.method {
        0 => {
            if compressed.len() > max_bytes {
                return Err(ExtensionError::invalid(
                    "Archive entry exceeds the maximum allowed size.",
                    None,
                ));
            }
            Ok(compressed.to_vec())
        }
        8 => {
            if compressed.len() > 64
                && entry.uncompressed_size
                    > compressed.len().saturating_mul(MAX_ZIP_EXPANSION_RATIO)
            {
                return Err(ExtensionError::invalid(
                    "Archive entry exceeds safe decompression limits.",
                    None,
                ));
            }
            let max_u64 = u64::try_from(max_bytes).unwrap_or(u64::MAX);
            let mut decoder =
                DeflateDecoder::new(Cursor::new(compressed)).take(max_u64.saturating_add(1));
            let mut out = Vec::with_capacity(entry.uncompressed_size.min(max_bytes));
            decoder.read_to_end(&mut out).map_err(|_| {
                ExtensionError::invalid("Archive entry failed decompression.", None)
            })?;
            if out.len() > max_bytes {
                return Err(ExtensionError::invalid(
                    "Archive entry exceeds the maximum allowed size.",
                    None,
                ));
            }
            if compressed.len() > 64
                && out.len() > compressed.len().saturating_mul(MAX_ZIP_EXPANSION_RATIO)
            {
                return Err(ExtensionError::invalid(
                    "Archive entry exceeds safe decompression limits.",
                    None,
                ));
            }
            Ok(out)
        }
        _ => Err(ExtensionError::invalid(
            "Archive uses an unsupported compression method.",
            None,
        )),
    }
}

fn read_u16_le(bytes: &[u8], offset: usize) -> Result<u16, ExtensionError> {
    let slice = bytes
        .get(offset..offset.saturating_add(2))
        .ok_or_else(|| ExtensionError::invalid("Archive header is truncated.", None))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, ExtensionError> {
    let slice = bytes
        .get(offset..offset.saturating_add(4))
        .ok_or_else(|| ExtensionError::invalid("Archive header is truncated.", None))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn extract_string_field(
    obj: &serde_json::Map<String, serde_json::Value>,
    keys: &[&str],
) -> Option<String> {
    for key in keys {
        if let Some(raw) = obj.get(*key).and_then(serde_json::Value::as_str) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

/// Extracts the final path segment from a URL if non-empty.
#[must_use]
pub(crate) fn filename_from_url(url: &Url) -> Option<String> {
    url.path_segments()
        .and_then(|mut segs| segs.rfind(|s| !s.is_empty()))
        .map(str::to_owned)
}

fn derive_fallback_name(
    file_name: Option<&str>,
    source_url: Option<&str>,
    default_label: &str,
) -> String {
    let candidate = file_name.map(str::to_owned).or_else(|| {
        source_url
            .and_then(|u| Url::parse(u).ok())
            .and_then(|u| filename_from_url(&u))
    });

    if let Some(raw) = candidate {
        let stem = Path::new(&raw)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&raw)
            .replace(['_', '-'], " ");
        let clean = stem.trim();
        if !clean.is_empty() {
            return clean.chars().take(64).collect();
        }
    }
    default_label.to_owned()
}
