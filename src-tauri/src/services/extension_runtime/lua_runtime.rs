//! Sandboxed pure-Rust Lua 5.4 runtime powered by `piccolo`.
//!
//! Uses `piccolo::Lua::core()` exclusively (base, coroutine, math, string, table — zero OS or
//! filesystem I/O), enforces strict per-call fuel and GC memory limits, exposes SSRF-safe host
//! HTTP (`http_get`, `GETDocument`) and JSON helpers (`json_decode`, `json_encode`), and executes
//! off the Tokio async runtime via `spawn_blocking`.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use piccolo::{
    Callback, CallbackReturn, Closure, Context as LuaContext, Executor, Fuel, Function,
    IntoValue as _, Lua, Table, Value as LuaValue,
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
use crate::services::extensions::{ExtensionError, RUNTIME_LUA_SCRIPT};

/// Fuel allotted per VM step slice before checking memory and slice budgets.
const LUA_FUEL_PER_SLICE: i32 = 4096;

/// Maximum VM step slices per invocation (~1,048,576 fuel units total).
const MAX_LUA_SLICES: usize = 256;

/// Maximum GC arena memory permitted for a single sandboxed Lua invocation (16 MiB).
const MAX_LUA_MEMORY_BYTES: usize = 16 * 1024 * 1024;

/// Maximum recursion depth when converting nested Lua tables to/from JSON.
const MAX_LUA_JSON_DEPTH: usize = 16;

/// Wall-clock timeout guarding any blocking Lua invocation.
const LUA_CALL_TIMEOUT: Duration = Duration::from_secs(15);

/// Sandboxed pure-Rust Lua [`SourceProvider`] powered by `piccolo`.
#[derive(Debug)]
pub(crate) struct LuaSourceProvider {
    script_source: Arc<str>,
    base_url: Option<Url>,
    transport: Arc<dyn SandboxedHttpTransport>,
}

impl LuaSourceProvider {
    /// Loads a Lua extension script from a standalone `.lua` file or `.zip` archive on disk.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] if the file cannot be read or contains no
    /// valid UTF-8 Lua script.
    pub(crate) fn from_package_path(
        package_path: &Path,
        base_url: Option<Url>,
        transport: Arc<dyn SandboxedHttpTransport>,
    ) -> Result<Self, ExtensionError> {
        let raw = std::fs::read(package_path).map_err(|e| {
            ExtensionError::invalid(
                "Unable to load Lua extension package from storage.",
                Some(redact_sensitive(&e.to_string())),
            )
        })?;
        let script = extract_lua_source(&raw)?;
        Ok(Self::from_script(script, base_url, transport))
    }

    /// Creates a [`LuaSourceProvider`] directly from UTF-8 Lua script source code.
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
        arg1: String,
        arg2: Option<i64>,
    ) -> Result<serde_json::Value, ExtensionError> {
        let script = Arc::clone(&self.script_source);
        let transport = Arc::clone(&self.transport);
        let handle = tokio::runtime::Handle::current();

        let fut = tokio::task::spawn_blocking(move || {
            execute_lua_action(&script, action, &arg1, arg2, transport, handle)
        });

        match tokio::time::timeout(LUA_CALL_TIMEOUT, fut).await {
            Ok(Ok(result)) => result,
            Ok(Err(join_err)) => Err(ExtensionError::Internal {
                message: format!("Lua runtime worker failed: {join_err}"),
            }),
            Err(_) => Err(ExtensionError::InvalidOrUnsupported {
                message: "Extension script execution timed out.".to_owned(),
                detail: Some("exceeded maximum execution time".to_owned()),
            }),
        }
    }
}

#[async_trait]
impl SourceProvider for LuaSourceProvider {
    fn runtime_kind(&self) -> &'static str {
        RUNTIME_LUA_SCRIPT
    }

    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_action("catalog", String::new(), Some(i64::from(safe_page)))
            .await?;
        normalize_catalog_page(&val, safe_page, self.base_url.as_ref())
    }

    async fn search(&self, query: &str, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_action("search", query.to_owned(), Some(i64::from(safe_page)))
            .await?;
        normalize_catalog_page(&val, safe_page, self.base_url.as_ref())
    }

    async fn manga_details(
        &self,
        manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError> {
        let val = self
            .invoke_action("manga_details", manga_id_or_url.to_owned(), None)
            .await?;
        normalize_manga_details(&val, manga_id_or_url, self.base_url.as_ref())
    }

    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
        let val = self
            .invoke_action("chapters", manga_id_or_url.to_owned(), None)
            .await?;
        normalize_chapters(&val, self.base_url.as_ref())
    }

    async fn pages(
        &self,
        chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
        let val = self
            .invoke_action("pages", chapter_id_or_url.to_owned(), None)
            .await?;
        normalize_pages(&val, self.base_url.as_ref())
    }
}

fn extract_lua_source(raw: &[u8]) -> Result<String, ExtensionError> {
    if raw.starts_with(b"PK\x03\x04") {
        let entries = parse_zip_central_directory(raw)?;
        let lua_entry = entries
            .iter()
            .find(|e| has_file_ext(&e.name, &["lua"]))
            .ok_or_else(|| {
                ExtensionError::invalid(
                    "Extension archive does not contain a runnable Lua script.",
                    None,
                )
            })?;
        let bytes = read_zip_entry_bytes(raw, lua_entry, MAX_ZIP_METADATA_ENTRY_BYTES)?;
        let text = String::from_utf8(bytes).map_err(|_| {
            ExtensionError::invalid("Extension Lua script is not valid UTF-8.", None)
        })?;
        return Ok(text.trim_start_matches('\u{feff}').to_owned());
    }
    let text = String::from_utf8(raw.to_vec())
        .map_err(|_| ExtensionError::invalid("Extension Lua script is not valid UTF-8.", None))?;
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

fn execute_lua_action(
    script: &str,
    action: &str,
    arg1: &str,
    arg2: Option<i64>,
    transport: Arc<dyn SandboxedHttpTransport>,
    handle: tokio::runtime::Handle,
) -> Result<serde_json::Value, ExtensionError> {
    let mut lua = Lua::core();

    lua.try_enter(|ctx| {
        register_lua_host_globals(ctx, transport, handle)?;
        Ok(())
    })
    .map_err(|e| ExtensionError::Internal {
        message: format!("failed to initialize Lua sandbox globals: {e}"),
    })?;

    // Step 1: Load and execute the extension chunk to obtain its returned module table (if any).
    let load_exec = lua
        .try_enter(|ctx| {
            let closure = Closure::load(ctx, Some("extension.lua"), script.as_bytes())?;
            Ok(ctx.stash(Executor::start(ctx, Function::Closure(closure), ())))
        })
        .map_err(|e| {
            ExtensionError::invalid(
                "Extension Lua script failed to compile.",
                Some(redact_sensitive(&e.to_string())),
            )
        })?;

    run_bounded_executor(&mut lua, &load_exec)?;

    // Step 2: Resolve the target handler function from the returned module table or globals.
    let call_exec = lua
        .try_enter(|ctx| {
            let module_val: LuaValue<'_> = ctx.fetch(&load_exec).take_result(ctx)??;
            let func = resolve_lua_handler(ctx, module_val, action).ok_or_else(|| {
                piccolo::Error::from_value(
                    format!("missing Lua handler for '{action}'").into_value(ctx),
                )
            })?;
            let arg1_lua = ctx.intern(arg1.as_bytes());
            let exec = match action {
                "catalog" => Executor::start(ctx, func, arg2.unwrap_or(1)),
                "search" => Executor::start(ctx, func, (arg1_lua, arg2.unwrap_or(1))),
                _ => Executor::start(ctx, func, arg1_lua),
            };
            Ok(ctx.stash(exec))
        })
        .map_err(|e| {
            ExtensionError::invalid(
                "Extension Lua script does not implement the requested operation.",
                Some(redact_sensitive(&e.to_string())),
            )
        })?;

    run_bounded_executor(&mut lua, &call_exec)?;

    // Step 3: Extract return value and convert into canonical serde_json::Value.
    lua.try_enter(|ctx| {
        let returned: LuaValue<'_> = ctx.fetch(&call_exec).take_result(ctx)??;
        let json = lua_value_to_json(returned, 0);
        Ok(json)
    })
    .map_err(|e| {
        ExtensionError::invalid(
            "Extension Lua execution returned an error.",
            Some(redact_sensitive(&e.to_string())),
        )
    })
}

fn run_bounded_executor(
    lua: &mut Lua,
    executor: &piccolo::StashedExecutor,
) -> Result<(), ExtensionError> {
    for _ in 0..MAX_LUA_SLICES {
        if lua.total_memory() > MAX_LUA_MEMORY_BYTES {
            return Err(ExtensionError::invalid(
                "Extension exceeded memory limits and was stopped.",
                Some("Lua memory budget exhausted".to_owned()),
            ));
        }
        let mut fuel = Fuel::with(LUA_FUEL_PER_SLICE);
        let finished = lua.enter(|ctx| ctx.fetch(executor).step(ctx, &mut fuel));
        if finished {
            return Ok(());
        }
    }

    Err(ExtensionError::invalid(
        "Extension exceeded execution step limits and was stopped.",
        Some("Lua fuel budget exhausted".to_owned()),
    ))
}

fn register_lua_host_globals(
    ctx: LuaContext<'_>,
    transport: Arc<dyn SandboxedHttpTransport>,
    handle: tokio::runtime::Handle,
) -> Result<(), piccolo::Error<'_>> {
    let http_cb = Callback::from_fn(&ctx, move |ctx, _exec, mut stack| {
        let url_val: piccolo::String<'_> = stack.consume(ctx)?;
        let url = String::from_utf8_lossy(url_val.as_bytes()).into_owned();
        let resp = handle
            .block_on(transport.send(SandboxedHttpRequest {
                method: SandboxedHttpMethod::Get,
                url,
                headers: BTreeMap::new(),
                body: None,
            }))
            .map_err(|e| {
                piccolo::Error::from_value(redact_sensitive(&e.to_string()).into_value(ctx))
            })?;
        let text = String::from_utf8_lossy(&resp.body).into_owned();
        stack.replace(ctx, text);
        Ok(CallbackReturn::Return)
    });

    ctx.set_global("http_get", http_cb)?;
    ctx.set_global("GETDocument", http_cb)?;

    let json_decode_cb = Callback::from_fn(&ctx, |ctx, _exec, mut stack| {
        let raw: piccolo::String<'_> = stack.consume(ctx)?;
        let parsed: serde_json::Value = serde_json::from_slice(raw.as_bytes()).map_err(|e| {
            piccolo::Error::from_value(format!("json_decode error: {e}").into_value(ctx))
        })?;
        let lua_val = json_to_lua_value(ctx, &parsed, 0)?;
        stack.replace(ctx, lua_val);
        Ok(CallbackReturn::Return)
    });
    ctx.set_global("json_decode", json_decode_cb)?;

    let json_encode_cb = Callback::from_fn(&ctx, |ctx, _exec, mut stack| {
        let val: LuaValue<'_> = stack.consume(ctx)?;
        let json = lua_value_to_json(val, 0);
        let text = serde_json::to_string(&json).unwrap_or_else(|_| "null".to_owned());
        stack.replace(ctx, text);
        Ok(CallbackReturn::Return)
    });
    ctx.set_global("json_encode", json_encode_cb)?;

    Ok(())
}

fn resolve_lua_handler<'gc>(
    ctx: LuaContext<'gc>,
    module_val: LuaValue<'gc>,
    action: &str,
) -> Option<Function<'gc>> {
    let candidates: &[&str] = match action {
        "catalog" => &["catalog", "getCatalog", "popular", "listings"],
        "search" => &["search", "searchManga", "searchNovels"],
        "manga_details" => &["manga_details", "mangaDetails", "details", "parseNovel"],
        "chapters" => &["chapters", "getChapters", "chapterList"],
        "pages" => &["pages", "getPages", "getPassage", "parseChapter"],
        _ => &[],
    };

    if let LuaValue::Table(tbl) = module_val {
        for name in candidates {
            if let LuaValue::Function(f) = tbl.get(ctx, *name) {
                return Some(f);
            }
        }
    }

    for name in candidates {
        if let LuaValue::Function(f) = ctx.get_global(*name) {
            return Some(f);
        }
    }

    None
}

fn lua_value_to_json(val: LuaValue<'_>, depth: usize) -> serde_json::Value {
    if depth >= MAX_LUA_JSON_DEPTH {
        return serde_json::Value::Null;
    }
    match val {
        LuaValue::Nil => serde_json::Value::Null,
        LuaValue::Boolean(b) => serde_json::Value::Bool(b),
        LuaValue::Integer(i) => serde_json::Value::Number(i.into()),
        LuaValue::Number(n) => serde_json::Number::from_f64(n)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        LuaValue::String(s) => {
            serde_json::Value::String(String::from_utf8_lossy(s.as_bytes()).into_owned())
        }
        LuaValue::Table(tbl) => lua_table_to_json(tbl, depth + 1),
        LuaValue::Function(_) | LuaValue::Thread(_) | LuaValue::UserData(_) => {
            serde_json::Value::Null
        }
    }
}

fn lua_table_to_json(tbl: Table<'_>, depth: usize) -> serde_json::Value {
    let mut int_entries: Vec<(i64, serde_json::Value)> = Vec::new();
    let mut map_entries = serde_json::Map::new();
    let mut all_positive_ints = true;

    for (k, v) in tbl {
        let converted = lua_value_to_json(v, depth);
        match k {
            LuaValue::Integer(i) if i >= 1 => {
                int_entries.push((i, converted));
            }
            LuaValue::String(s) => {
                all_positive_ints = false;
                let key = String::from_utf8_lossy(s.as_bytes()).into_owned();
                map_entries.insert(key, converted);
            }
            LuaValue::Integer(i) => {
                all_positive_ints = false;
                map_entries.insert(i.to_string(), converted);
            }
            LuaValue::Number(n) => {
                all_positive_ints = false;
                map_entries.insert(n.to_string(), converted);
            }
            _ => {
                all_positive_ints = false;
            }
        }
    }

    if all_positive_ints && !int_entries.is_empty() {
        int_entries.sort_by_key(|(idx, _)| *idx);
        let is_contiguous = int_entries
            .iter()
            .enumerate()
            .all(|(pos, (idx, _))| i64::try_from(pos + 1).ok() == Some(*idx));
        if is_contiguous {
            return serde_json::Value::Array(int_entries.into_iter().map(|(_, v)| v).collect());
        }
    }

    for (idx, val) in int_entries {
        map_entries.insert(idx.to_string(), val);
    }
    serde_json::Value::Object(map_entries)
}

fn json_to_lua_value<'gc>(
    ctx: LuaContext<'gc>,
    val: &serde_json::Value,
    depth: usize,
) -> Result<LuaValue<'gc>, piccolo::Error<'gc>> {
    if depth >= MAX_LUA_JSON_DEPTH {
        return Ok(LuaValue::Nil);
    }
    match val {
        serde_json::Value::Null => Ok(LuaValue::Nil),
        serde_json::Value::Bool(b) => Ok(LuaValue::Boolean(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(LuaValue::Integer(i))
            } else if let Some(f) = n.as_f64() {
                Ok(LuaValue::Number(f))
            } else {
                Ok(LuaValue::Nil)
            }
        }
        serde_json::Value::String(s) => Ok(LuaValue::String(ctx.intern(s.as_bytes()))),
        serde_json::Value::Array(arr) => {
            let tbl = Table::new(&ctx);
            for (idx, item) in arr.iter().enumerate() {
                let lua_item = json_to_lua_value(ctx, item, depth + 1)?;
                let one_based = i64::try_from(idx.saturating_add(1)).unwrap_or(i64::MAX);
                tbl.set(ctx, one_based, lua_item)?;
            }
            Ok(LuaValue::Table(tbl))
        }
        serde_json::Value::Object(map) => {
            let tbl = Table::new(&ctx);
            for (k, v) in map {
                let lua_item = json_to_lua_value(ctx, v, depth + 1)?;
                tbl.set(ctx, ctx.intern(k.as_bytes()), lua_item)?;
            }
            Ok(LuaValue::Table(tbl))
        }
    }
}
