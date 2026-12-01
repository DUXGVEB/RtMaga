//! Sandboxed JavaScript / TypeScript bundle runtime powered by pure-Rust `boa_engine`.
//!
//! Enforces strict loop-iteration, recursion, stack, and wall-clock execution limits on every call,
//! exposes an SSRF-validated host HTTP bridge (`rtmagaHttpGet`, `rtmagaHttpPost`, `fetchSync`),
//! and executes off the Tokio async runtime via `spawn_blocking` with zero `unsafe` code.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use boa_engine::property::Attribute;
use boa_engine::{
    Context, JsArgs, JsNativeError, JsResult, JsValue, NativeFunction, Source, js_string,
};
use url::Url;

use crate::repo::diagnostics::redact_sensitive;
use crate::services::extension_runtime::fingerprint::{
    MAX_ZIP_METADATA_ENTRY_BYTES, has_file_ext, parse_zip_central_directory, read_zip_entry_bytes,
};
use crate::services::extension_runtime::provider::{
    ExtensionCatalogPage, ExtensionChapterEntry, ExtensionMangaDetails, ExtensionPageItem,
    SandboxedHttpMethod, SandboxedHttpRequest, SandboxedHttpTransport, SourceProvider,
    normalize_catalog_page, normalize_chapters, normalize_manga_details, normalize_pages,
};
use crate::services::extensions::{ExtensionError, RUNTIME_JS_SCRIPT};

/// Maximum loop iterations allowed per JS invocation to defeat infinite loops.
const MAX_JS_LOOP_ITERATIONS: u64 = 500_000;

/// Maximum JS call recursion depth.
const MAX_JS_RECURSION_DEPTH: usize = 128;

/// Maximum JS VM stack size.
const MAX_JS_STACK_SIZE: usize = 4096;

/// Maximum serialized JSON payload returned by a JS extension (4 MiB).
const MAX_JS_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Wall-clock timeout guarding any blocking JavaScript invocation.
const JS_CALL_TIMEOUT: Duration = Duration::from_secs(15);

/// Host bridge handle bound only for the duration of a single `spawn_blocking` JS invocation.
struct JsHostBridge {
    transport: Arc<dyn SandboxedHttpTransport>,
    handle: tokio::runtime::Handle,
}

thread_local! {
    static ACTIVE_JS_BRIDGE: RefCell<Option<JsHostBridge>> = const { RefCell::new(None) };
}

/// RAII scope guard that clears [`ACTIVE_JS_BRIDGE`] when the blocking JS call returns or unwinds.
struct JsBridgeScopeGuard;

impl JsBridgeScopeGuard {
    fn install(transport: Arc<dyn SandboxedHttpTransport>, handle: tokio::runtime::Handle) -> Self {
        ACTIVE_JS_BRIDGE.with(|slot| {
            *slot.borrow_mut() = Some(JsHostBridge { transport, handle });
        });
        Self
    }
}

impl Drop for JsBridgeScopeGuard {
    fn drop(&mut self) {
        ACTIVE_JS_BRIDGE.with(|slot| {
            let _ = slot.borrow_mut().take();
        });
    }
}

/// Sandboxed JavaScript [`SourceProvider`] powered by `boa_engine`.
#[derive(Debug)]
pub(crate) struct JsSourceProvider {
    script_source: Arc<str>,
    base_url: Option<Url>,
    transport: Arc<dyn SandboxedHttpTransport>,
}

impl JsSourceProvider {
    /// Loads a JS bundle from an installed package path (`.js`, `.mjs`, `.cjs`, `.ts`, `.stt`,
    /// `.zip`) or from inline `payload`/`sourceCode` stored in `manifest_json`.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] if no valid UTF-8 script payload is found.
    pub(crate) fn from_installed(
        manifest_json: &str,
        package_path: Option<&Path>,
        base_url: Option<Url>,
        transport: Arc<dyn SandboxedHttpTransport>,
    ) -> Result<Self, ExtensionError> {
        if let Some(pkg) = package_path {
            let raw = std::fs::read(pkg).map_err(|e| {
                ExtensionError::invalid(
                    "Unable to load script extension package from storage.",
                    Some(redact_sensitive(&e.to_string())),
                )
            })?;
            let script = extract_js_source(&raw)?;
            return Ok(Self::from_script(script, base_url, transport));
        }

        if let Ok(val) = serde_json::from_str::<serde_json::Value>(manifest_json)
            && let Some(obj) = val.as_object()
            && let Some(inline) = obj
                .get("payload")
                .or_else(|| obj.get("sourceCode"))
                .or_else(|| obj.get("script"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            return Ok(Self::from_script(inline.to_owned(), base_url, transport));
        }

        Err(ExtensionError::invalid(
            "Script extension does not have an executable module payload.",
            None,
        ))
    }

    /// Creates a [`JsSourceProvider`] directly from UTF-8 JavaScript source code.
    #[must_use]
    pub(crate) fn from_script(
        script: impl Into<String>,
        base_url: Option<Url>,
        transport: Arc<dyn SandboxedHttpTransport>,
    ) -> Self {
        Self {
            script_source: Arc::from(script.into()),
            base_url,
            transport,
        }
    }

    async fn invoke_action(
        &self,
        action: &'static str,
        args_json: serde_json::Value,
    ) -> Result<serde_json::Value, ExtensionError> {
        let script = Arc::clone(&self.script_source);
        let transport = Arc::clone(&self.transport);
        let handle = tokio::runtime::Handle::current();
        let args_str = serde_json::to_string(&args_json).map_err(|e| ExtensionError::Internal {
            message: format!("failed to serialize script arguments: {e}"),
        })?;

        let fut = tokio::task::spawn_blocking(move || {
            execute_js_action(&script, action, &args_str, transport, handle)
        });

        match tokio::time::timeout(JS_CALL_TIMEOUT, fut).await {
            Ok(Ok(result)) => result,
            Ok(Err(join_err)) => Err(ExtensionError::Internal {
                message: format!("JavaScript runtime worker failed: {join_err}"),
            }),
            Err(_) => Err(ExtensionError::InvalidOrUnsupported {
                message: "Extension script execution timed out.".to_owned(),
                detail: Some("exceeded maximum execution time".to_owned()),
            }),
        }
    }
}

#[async_trait]
impl SourceProvider for JsSourceProvider {
    fn runtime_kind(&self) -> &'static str {
        RUNTIME_JS_SCRIPT
    }

    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_action("catalog", serde_json::json!({ "page": safe_page }))
            .await?;
        normalize_catalog_page(&val, safe_page, self.base_url.as_ref())
    }

    async fn search(&self, query: &str, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_action(
                "search",
                serde_json::json!({ "query": query, "page": safe_page }),
            )
            .await?;
        normalize_catalog_page(&val, safe_page, self.base_url.as_ref())
    }

    async fn manga_details(
        &self,
        manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError> {
        let val = self
            .invoke_action(
                "manga_details",
                serde_json::json!({ "id": manga_id_or_url }),
            )
            .await?;
        normalize_manga_details(&val, manga_id_or_url, self.base_url.as_ref())
    }

    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
        let val = self
            .invoke_action("chapters", serde_json::json!({ "id": manga_id_or_url }))
            .await?;
        normalize_chapters(&val, self.base_url.as_ref())
    }

    async fn pages(
        &self,
        chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
        let val = self
            .invoke_action("pages", serde_json::json!({ "id": chapter_id_or_url }))
            .await?;
        normalize_pages(&val, self.base_url.as_ref())
    }
}

fn extract_js_source(raw: &[u8]) -> Result<String, ExtensionError> {
    if raw.starts_with(b"PK\x03\x04") {
        let entries = parse_zip_central_directory(raw)?;
        let js_entry = entries
            .iter()
            .find(|e| has_file_ext(&e.name, &["js", "mjs", "cjs", "ts"]))
            .ok_or_else(|| {
                ExtensionError::invalid(
                    "Extension archive does not contain a runnable script module.",
                    None,
                )
            })?;
        let bytes = read_zip_entry_bytes(raw, js_entry, MAX_ZIP_METADATA_ENTRY_BYTES)?;
        let text = String::from_utf8(bytes).map_err(|_| {
            ExtensionError::invalid("Extension script payload is not valid UTF-8.", None)
        })?;
        return Ok(text.trim_start_matches('\u{feff}').to_owned());
    }
    let text = String::from_utf8(raw.to_vec()).map_err(|_| {
        ExtensionError::invalid("Extension script payload is not valid UTF-8.", None)
    })?;
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

fn js_host_http_get(_this: &JsValue, args: &[JsValue], context: &mut Context) -> JsResult<JsValue> {
    let url = args
        .get_or_undefined(0)
        .to_string(context)?
        .to_std_string_escaped();
    let headers = parse_optional_headers_arg(args.get(1), context)?;
    perform_bridge_http(SandboxedHttpMethod::Get, url, headers, None)
}

fn js_host_http_post(
    _this: &JsValue,
    args: &[JsValue],
    context: &mut Context,
) -> JsResult<JsValue> {
    let url = args
        .get_or_undefined(0)
        .to_string(context)?
        .to_std_string_escaped();
    let body = args
        .get_or_undefined(1)
        .to_string(context)?
        .to_std_string_escaped()
        .into_bytes();
    let headers = parse_optional_headers_arg(args.get(2), context)?;
    perform_bridge_http(SandboxedHttpMethod::Post, url, headers, Some(body))
}

fn parse_optional_headers_arg(
    arg: Option<&JsValue>,
    context: &mut Context,
) -> JsResult<BTreeMap<String, String>> {
    let Some(val) = arg.filter(|v| !v.is_undefined() && !v.is_null()) else {
        return Ok(BTreeMap::new());
    };
    let raw = val.to_string(context)?.to_std_string_escaped();
    let parsed = serde_json::from_str::<BTreeMap<String, String>>(&raw).unwrap_or_default();
    Ok(parsed)
}

fn perform_bridge_http(
    method: SandboxedHttpMethod,
    url: String,
    headers: BTreeMap<String, String>,
    body: Option<Vec<u8>>,
) -> JsResult<JsValue> {
    let outcome = ACTIVE_JS_BRIDGE.with(|slot| {
        let borrow = slot.borrow();
        let Some(bridge) = borrow.as_ref() else {
            return Err("extension host HTTP bridge is unavailable".to_owned());
        };
        let transport = Arc::clone(&bridge.transport);
        let handle = bridge.handle.clone();
        drop(borrow);
        handle
            .block_on(transport.send(SandboxedHttpRequest {
                method,
                url,
                headers,
                body,
            }))
            .map_err(|e| redact_sensitive(&e.to_string()))
    });

    match outcome {
        Ok(resp) => {
            let text = String::from_utf8_lossy(&resp.body).into_owned();
            Ok(JsValue::from(js_string!(text)))
        }
        Err(msg) => Err(JsNativeError::error().with_message(msg).into()),
    }
}

fn execute_js_action(
    raw_script: &str,
    action: &str,
    args_json: &str,
    transport: Arc<dyn SandboxedHttpTransport>,
    handle: tokio::runtime::Handle,
) -> Result<serde_json::Value, ExtensionError> {
    let _guard = JsBridgeScopeGuard::install(transport, handle);
    let mut context = Context::default();
    context
        .runtime_limits_mut()
        .set_loop_iteration_limit(MAX_JS_LOOP_ITERATIONS);
    context
        .runtime_limits_mut()
        .set_recursion_limit(MAX_JS_RECURSION_DEPTH);
    context
        .runtime_limits_mut()
        .set_stack_size_limit(MAX_JS_STACK_SIZE);

    context
        .register_global_builtin_callable(
            js_string!("rtmagaHttpGet"),
            2,
            NativeFunction::from_fn_ptr(js_host_http_get),
        )
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to register JS HTTP GET bridge: {e}"),
        })?;
    context
        .register_global_builtin_callable(
            js_string!("rtmagaHttpPost"),
            3,
            NativeFunction::from_fn_ptr(js_host_http_post),
        )
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to register JS HTTP POST bridge: {e}"),
        })?;
    context
        .register_global_property(
            js_string!("__rtmaga_action"),
            js_string!(action),
            Attribute::READONLY,
        )
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to register JS action: {e}"),
        })?;
    context
        .register_global_property(
            js_string!("__rtmaga_args"),
            js_string!(args_json),
            Attribute::READONLY,
        )
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to register JS args: {e}"),
        })?;

    let normalized_script = normalize_esm_module_syntax(raw_script);
    let harness = build_js_harness(&normalized_script);

    let eval_result = context.eval(Source::from_bytes(&harness)).map_err(|e| {
        let msg = redact_sensitive(&e.to_string());
        if msg.to_ascii_lowercase().contains("limit") {
            ExtensionError::invalid(
                "Extension script exceeded execution limits and was stopped.",
                Some(msg),
            )
        } else {
            ExtensionError::invalid("Extension script execution failed.", Some(msg))
        }
    })?;

    let out_str = eval_result
        .to_string(&mut context)
        .map_err(|e| {
            ExtensionError::invalid(
                "Extension script returned a non-serializable result.",
                Some(redact_sensitive(&e.to_string())),
            )
        })?
        .to_std_string_escaped();

    if out_str.len() > MAX_JS_OUTPUT_BYTES {
        return Err(ExtensionError::invalid(
            "Extension script returned an oversized payload.",
            None,
        ));
    }

    serde_json::from_str(&out_str).map_err(|e| {
        ExtensionError::invalid(
            "Extension script returned malformed JSON.",
            Some(redact_sensitive(&e.to_string())),
        )
    })
}

/// Lightweight transformation allowing simple `export default` / `export function` / `export const`
/// bundles to run cleanly inside standard CommonJS-wrapped script evaluation.
fn normalize_esm_module_syntax(source: &str) -> String {
    let mut out = String::with_capacity(source.len().saturating_add(64));
    for line in source.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("export default ") {
            out.push_str("module.exports = ");
            out.push_str(rest);
        } else if let Some(rest) = trimmed.strip_prefix("export function ") {
            out.push_str("function ");
            out.push_str(rest);
            if let Some(name) = rest
                .split('(')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push('\n');
                out.push_str("module.exports.");
                out.push_str(name);
                out.push_str(" = ");
                out.push_str(name);
                out.push(';');
            }
        } else if let Some(rest) = trimmed.strip_prefix("export const ") {
            out.push_str("const ");
            out.push_str(rest);
            if let Some(name) = rest
                .split('=')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                out.push('\n');
                out.push_str("module.exports.");
                out.push_str(name);
                out.push_str(" = ");
                out.push_str(name);
                out.push(';');
            }
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

fn build_js_harness(user_script: &str) -> String {
    format!(
        r#"(function() {{
  var module = {{ exports: {{}} }};
  var exports = module.exports;
  var console = {{ log: function() {{}}, warn: function() {{}}, error: function() {{}} }};
  function fetchSync(url, opts) {{
    var method = (opts && opts.method) ? String(opts.method).toUpperCase() : "GET";
    var hdrs = (opts && opts.headers) ? JSON.stringify(opts.headers) : undefined;
    var body = (method === "POST")
      ? rtmagaHttpPost(String(url), opts && opts.body ? String(opts.body) : "", hdrs)
      : rtmagaHttpGet(String(url), hdrs);
    return {{
      ok: true,
      status: 200,
      text: function() {{ return body; }},
      json: function() {{ return JSON.parse(body); }}
    }};
  }}
  {user_script}
  var root = (module && module.exports && (typeof module.exports === "object" || typeof module.exports === "function"))
    ? (module.exports.default || module.exports)
    : exports;
  if (typeof root === "function") {{
    try {{ root = new root(); }} catch (_e) {{}}
  }}
  var args = JSON.parse(__rtmaga_args);
  var action = String(__rtmaga_action);
  function pick(names) {{
    for (var i = 0; i < names.length; i++) {{
      if (root && typeof root[names[i]] === "function") return root[names[i]].bind(root);
      if (typeof globalThis[names[i]] === "function") return globalThis[names[i]];
    }}
    return null;
  }}
  var fn = null;
  var result = null;
  if (action === "catalog") {{
    fn = pick(["catalog", "getCatalog", "getPopular", "popular", "popularNovels", "getLatestUpdates"]);
    if (!fn) throw new Error("missing catalog function");
    result = fn(args.page || 1);
  }} else if (action === "search") {{
    fn = pick(["search", "searchManga", "searchNovels", "searchResults"]);
    if (!fn) throw new Error("missing search function");
    result = fn(args.query || "", args.page || 1);
  }} else if (action === "manga_details") {{
    fn = pick(["mangaDetails", "manga_details", "getMangaDetails", "details", "parseNovel", "extractDetails"]);
    if (!fn) throw new Error("missing mangaDetails function");
    result = fn(args.id || "");
  }} else if (action === "chapters") {{
    fn = pick(["chapters", "getChapters", "chapterList", "getChapterList"]);
    if (!fn) throw new Error("missing chapters function");
    result = fn(args.id || "");
  }} else if (action === "pages") {{
    fn = pick(["pages", "getPages", "getChapterPages", "parseChapter", "getPageList"]);
    if (!fn) throw new Error("missing pages function");
    result = fn(args.id || "");
  }} else {{
    throw new Error("unsupported extension action");
  }}
  return JSON.stringify(result === undefined ? null : result);
}})()"#
    )
}
