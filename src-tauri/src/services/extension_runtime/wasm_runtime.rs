//! Sandboxed WebAssembly (`wasmi`) extension runtime with strict fuel and linear-memory caps.
//!
//! Compiles validated `.wasm` binaries (standalone or extracted from `.aix`/`.zip` archives) once
//! on lazy load and executes each [`SourceProvider`] invocation in a fresh memory-limited and
//! fuel-metered `wasmi::Store` off the Tokio async runtime.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use url::Url;
use wasmi::{
    Caller, Config, Engine, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
};

use crate::repo::diagnostics::redact_sensitive;
use crate::services::extension_runtime::fingerprint::{
    MAX_EXTENSION_PACKAGE_BYTES, has_file_ext, is_valid_wasm_magic, parse_zip_central_directory,
    read_zip_entry_bytes,
};
use crate::services::extension_runtime::provider::{
    ExtensionCatalogPage, ExtensionChapterEntry, ExtensionMangaDetails, ExtensionPageItem,
    SandboxedHttpMethod, SandboxedHttpRequest, SandboxedHttpTransport, SourceProvider,
    normalize_catalog_page, normalize_chapters, normalize_manga_details, normalize_pages,
};
use crate::services::extensions::{ExtensionError, RUNTIME_WASM_MODULE};

/// Fuel budget per WebAssembly call to prevent infinite loops from stalling the app.
const MAX_WASM_FUEL: u64 = 5_000_000;

/// Maximum linear memory allowed per sandboxed WebAssembly store (16 MiB).
const MAX_WASM_MEMORY_BYTES: usize = 16 * 1024 * 1024;

/// Maximum table elements allowed per sandboxed WebAssembly store.
const MAX_WASM_TABLE_ELEMENTS: usize = 1024;

/// Maximum serialized JSON payload read back from guest WebAssembly linear memory (4 MiB).
const MAX_WASM_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Wall-clock timeout guarding any blocking WebAssembly invocation.
const WASM_CALL_TIMEOUT: Duration = Duration::from_secs(15);

/// Maximum log line length accepted from a guest module's `env.log` host import.
const MAX_WASM_LOG_BYTES: usize = 512;

/// Host state attached to each per-call [`wasmi::Store`].
struct WasmHostState {
    limits: StoreLimits,
    transport: Arc<dyn SandboxedHttpTransport>,
    tokio_handle: tokio::runtime::Handle,
    aborted_reason: Option<String>,
}

/// Sandboxed WebAssembly [`SourceProvider`] powered by pure-Rust `wasmi`.
#[derive(Debug)]
pub(crate) struct WasmSourceProvider {
    engine: Engine,
    module: Module,
    base_url: Option<Url>,
    transport: Arc<dyn SandboxedHttpTransport>,
}

impl WasmSourceProvider {
    /// Compiles and validates a standalone `.wasm` binary or `.aix`/`.zip` package from disk.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] if the file cannot be read, does not
    /// contain a valid WebAssembly binary, or fails `wasmi` module validation.
    pub(crate) fn from_package_path(
        package_path: &Path,
        base_url: Option<Url>,
        transport: Arc<dyn SandboxedHttpTransport>,
    ) -> Result<Self, ExtensionError> {
        let raw = std::fs::read(package_path).map_err(|e| {
            ExtensionError::invalid(
                "Unable to load extension module package from storage.",
                Some(redact_sensitive(&e.to_string())),
            )
        })?;
        let wasm_bytes = extract_wasm_bytes(&raw)?;
        Self::from_wasm_bytes(&wasm_bytes, base_url, transport)
    }

    /// Compiles and validates raw WebAssembly v1 binary bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ExtensionError::InvalidOrUnsupported`] if the binary header or bytecode is
    /// invalid.
    pub(crate) fn from_wasm_bytes(
        wasm_bytes: &[u8],
        base_url: Option<Url>,
        transport: Arc<dyn SandboxedHttpTransport>,
    ) -> Result<Self, ExtensionError> {
        if !is_valid_wasm_magic(wasm_bytes) {
            return Err(ExtensionError::invalid(
                "Invalid or corrupted WebAssembly extension binary.",
                None,
            ));
        }

        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, wasm_bytes).map_err(|e| {
            ExtensionError::invalid(
                "Extension WebAssembly module failed validation.",
                Some(redact_sensitive(&e.to_string())),
            )
        })?;

        Ok(Self {
            engine,
            module,
            base_url,
            transport,
        })
    }

    async fn invoke_json(
        &self,
        export_name: &'static str,
        op_name: &'static str,
        request_payload: serde_json::Value,
    ) -> Result<serde_json::Value, ExtensionError> {
        let engine = self.engine.clone();
        let module = self.module.clone();
        let transport = Arc::clone(&self.transport);
        let handle = tokio::runtime::Handle::current();
        let input_bytes =
            serde_json::to_vec(&request_payload).map_err(|e| ExtensionError::Internal {
                message: format!("failed to serialize runtime request: {e}"),
            })?;

        let fut = tokio::task::spawn_blocking(move || {
            execute_wasm_call(
                &engine,
                &module,
                transport,
                handle,
                export_name,
                op_name,
                &input_bytes,
            )
        });

        match tokio::time::timeout(WASM_CALL_TIMEOUT, fut).await {
            Ok(Ok(result)) => result,
            Ok(Err(join_err)) => Err(ExtensionError::Internal {
                message: format!("WebAssembly worker failed: {join_err}"),
            }),
            Err(_) => Err(ExtensionError::InvalidOrUnsupported {
                message: "Extension execution timed out.".to_owned(),
                detail: Some("exceeded maximum execution time".to_owned()),
            }),
        }
    }
}

#[async_trait]
impl SourceProvider for WasmSourceProvider {
    fn runtime_kind(&self) -> &'static str {
        RUNTIME_WASM_MODULE
    }

    async fn catalog(&self, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_json(
                "rtmaga_catalog",
                "catalog",
                serde_json::json!({ "op": "catalog", "page": safe_page }),
            )
            .await?;
        normalize_catalog_page(&val, safe_page, self.base_url.as_ref())
    }

    async fn search(&self, query: &str, page: u32) -> Result<ExtensionCatalogPage, ExtensionError> {
        let safe_page = page.max(1);
        let val = self
            .invoke_json(
                "rtmaga_search",
                "search",
                serde_json::json!({ "op": "search", "query": query, "page": safe_page }),
            )
            .await?;
        normalize_catalog_page(&val, safe_page, self.base_url.as_ref())
    }

    async fn manga_details(
        &self,
        manga_id_or_url: &str,
    ) -> Result<ExtensionMangaDetails, ExtensionError> {
        let val = self
            .invoke_json(
                "rtmaga_manga_details",
                "manga_details",
                serde_json::json!({ "op": "manga_details", "id": manga_id_or_url }),
            )
            .await?;
        normalize_manga_details(&val, manga_id_or_url, self.base_url.as_ref())
    }

    async fn chapters(
        &self,
        manga_id_or_url: &str,
    ) -> Result<Vec<ExtensionChapterEntry>, ExtensionError> {
        let val = self
            .invoke_json(
                "rtmaga_chapters",
                "chapters",
                serde_json::json!({ "op": "chapters", "id": manga_id_or_url }),
            )
            .await?;
        normalize_chapters(&val, self.base_url.as_ref())
    }

    async fn pages(
        &self,
        chapter_id_or_url: &str,
    ) -> Result<Vec<ExtensionPageItem>, ExtensionError> {
        let val = self
            .invoke_json(
                "rtmaga_pages",
                "pages",
                serde_json::json!({ "op": "pages", "id": chapter_id_or_url }),
            )
            .await?;
        normalize_pages(&val, self.base_url.as_ref())
    }
}

fn extract_wasm_bytes(raw: &[u8]) -> Result<Vec<u8>, ExtensionError> {
    if is_valid_wasm_magic(raw) {
        return Ok(raw.to_vec());
    }
    if raw.starts_with(b"PK\x03\x04") {
        let entries = parse_zip_central_directory(raw)?;
        let wasm_entry = entries
            .iter()
            .find(|e| has_file_ext(&e.name, &["wasm"]))
            .ok_or_else(|| {
                ExtensionError::invalid(
                    "Extension archive does not contain a WebAssembly binary.",
                    None,
                )
            })?;
        return read_zip_entry_bytes(raw, wasm_entry, MAX_EXTENSION_PACKAGE_BYTES);
    }
    Err(ExtensionError::invalid(
        "Invalid or corrupted WebAssembly extension package.",
        None,
    ))
}

fn execute_wasm_call(
    engine: &Engine,
    module: &Module,
    transport: Arc<dyn SandboxedHttpTransport>,
    tokio_handle: tokio::runtime::Handle,
    export_name: &str,
    op_name: &str,
    input_bytes: &[u8],
) -> Result<serde_json::Value, ExtensionError> {
    let limits = StoreLimitsBuilder::new()
        .memory_size(MAX_WASM_MEMORY_BYTES)
        .table_elements(MAX_WASM_TABLE_ELEMENTS)
        .instances(4)
        .memories(2)
        .tables(4)
        .build();

    let mut store = Store::new(
        engine,
        WasmHostState {
            limits,
            transport,
            tokio_handle,
            aborted_reason: None,
        },
    );
    store.limiter(|state| &mut state.limits);
    store
        .set_fuel(MAX_WASM_FUEL)
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to initialize execution fuel: {e}"),
        })?;

    let mut linker = Linker::<WasmHostState>::new(engine);
    register_host_imports(&mut linker)?;

    let instance = linker
        .instantiate_and_start(&mut store, module)
        .map_err(|e| {
            ExtensionError::invalid(
                "Extension WebAssembly module could not be instantiated.",
                Some(redact_sensitive(&e.to_string())),
            )
        })?;

    let packed_result =
        dispatch_wasm_export(&mut store, instance, export_name, op_name, input_bytes)?;
    if let Some(reason) = store.data().aborted_reason.as_deref() {
        return Err(ExtensionError::invalid(
            "Extension execution aborted.",
            Some(redact_sensitive(reason)),
        ));
    }

    read_packed_json(&store, instance, packed_result)
}

fn register_host_imports(linker: &mut Linker<WasmHostState>) -> Result<(), ExtensionError> {
    linker
        .func_wrap(
            "env",
            "http_get",
            |mut caller: Caller<'_, WasmHostState>,
             url_ptr: i32,
             url_len: i32,
             out_ptr: i32,
             out_cap: i32|
             -> i32 {
                handle_wasm_http_get(&mut caller, url_ptr, url_len, out_ptr, out_cap)
            },
        )
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to register host import: {e}"),
        })?;

    linker
        .func_wrap(
            "env",
            "log",
            |caller: Caller<'_, WasmHostState>, ptr: i32, len: i32| {
                if let Some(mem) = caller
                    .get_export("memory")
                    .and_then(wasmi::Extern::into_memory)
                    && let Ok(start) = usize::try_from(ptr)
                    && let Ok(length) = usize::try_from(len)
                {
                    let clamped = length.min(MAX_WASM_LOG_BYTES);
                    let mut buf = vec![0_u8; clamped];
                    if mem.read(&caller, start, &mut buf).is_ok() {
                        let msg = redact_sensitive(&String::from_utf8_lossy(&buf));
                        tracing::debug!(target: "extension_wasm", "{msg}");
                    }
                }
            },
        )
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to register log host import: {e}"),
        })?;

    linker
        .func_wrap(
            "env",
            "abort",
            |mut caller: Caller<'_, WasmHostState>,
             msg_ptr: i32,
             msg_len: i32,
             _line: i32,
             _col: i32| {
                let mut reason = "guest abort".to_owned();
                if let Some(mem) = caller
                    .get_export("memory")
                    .and_then(wasmi::Extern::into_memory)
                    && let Ok(start) = usize::try_from(msg_ptr)
                    && let Ok(length) = usize::try_from(msg_len)
                {
                    let clamped = length.min(MAX_WASM_LOG_BYTES);
                    let mut buf = vec![0_u8; clamped];
                    if mem.read(&caller, start, &mut buf).is_ok() {
                        reason = String::from_utf8_lossy(&buf).into_owned();
                    }
                }
                caller.data_mut().aborted_reason = Some(reason);
            },
        )
        .map_err(|e| ExtensionError::Internal {
            message: format!("failed to register abort host import: {e}"),
        })?;

    Ok(())
}

fn handle_wasm_http_get(
    caller: &mut Caller<'_, WasmHostState>,
    url_ptr: i32,
    url_len: i32,
    out_ptr: i32,
    out_cap: i32,
) -> i32 {
    let Ok(u_ptr) = usize::try_from(url_ptr) else {
        return -1;
    };
    let Ok(u_len) = usize::try_from(url_len) else {
        return -1;
    };
    let Ok(o_ptr) = usize::try_from(out_ptr) else {
        return -1;
    };
    let Ok(o_cap) = usize::try_from(out_cap) else {
        return -1;
    };
    if u_len == 0 || u_len > 4096 {
        return -1;
    }

    let Some(memory) = caller
        .get_export("memory")
        .and_then(wasmi::Extern::into_memory)
    else {
        return -1;
    };

    let mut url_bytes = vec![0_u8; u_len];
    if memory.read(&*caller, u_ptr, &mut url_bytes).is_err() {
        return -1;
    }
    let Ok(target_url) = String::from_utf8(url_bytes) else {
        return -1;
    };

    let transport = Arc::clone(&caller.data().transport);
    let handle = caller.data().tokio_handle.clone();
    let resp = handle.block_on(transport.send(SandboxedHttpRequest {
        method: SandboxedHttpMethod::Get,
        url: target_url,
        headers: BTreeMap::new(),
        body: None,
    }));

    let Ok(ok_resp) = resp else {
        return -1;
    };
    if ok_resp.body.len() > o_cap {
        return -2;
    }
    if memory.write(&mut *caller, o_ptr, &ok_resp.body).is_err() {
        return -1;
    }
    i32::try_from(ok_resp.body.len()).unwrap_or(-2)
}

fn dispatch_wasm_export(
    store: &mut Store<WasmHostState>,
    instance: Instance,
    export_name: &str,
    op_name: &str,
    input_bytes: &[u8],
) -> Result<i64, ExtensionError> {
    // 1. Prefer typed `(ptr: i32, len: i32) -> i64` on action-specific or generic export.
    for candidate in [export_name, op_name, "rtmaga_invoke"] {
        if let Ok(func) = instance.get_typed_func::<(i32, i32), i64>(&*store, candidate) {
            let (ptr, len) = write_guest_input(store, instance, input_bytes)?;
            return func.call(store, (ptr, len)).map_err(|e| map_wasm_trap(&e));
        }
    }

    // 2. Fallback to zero-arg `() -> i64` action export (convenient for static catalog exports).
    for candidate in [export_name, op_name] {
        if let Ok(func) = instance.get_typed_func::<(), i64>(&*store, candidate) {
            return func.call(store, ()).map_err(|e| map_wasm_trap(&e));
        }
    }

    Err(ExtensionError::invalid(
        "Extension module does not export the requested source operation.",
        Some(format!("missing export '{export_name}'")),
    ))
}

fn write_guest_input(
    store: &mut Store<WasmHostState>,
    instance: Instance,
    input_bytes: &[u8],
) -> Result<(i32, i32), ExtensionError> {
    let len_i32 = i32::try_from(input_bytes.len()).map_err(|_| {
        ExtensionError::invalid("Request payload exceeds WebAssembly address bounds.", None)
    })?;
    if input_bytes.is_empty() {
        return Ok((0, 0));
    }

    let memory = instance.get_memory(&*store, "memory").ok_or_else(|| {
        ExtensionError::invalid("Extension WebAssembly module does not export memory.", None)
    })?;

    let ptr_i32 = if let Ok(alloc) = instance.get_typed_func::<i32, i32>(&*store, "alloc") {
        alloc
            .call(&mut *store, len_i32)
            .map_err(|e| map_wasm_trap(&e))?
    } else {
        0
    };
    let ptr_usize = usize::try_from(ptr_i32).map_err(|_| {
        ExtensionError::invalid(
            "Extension allocator returned a negative memory offset.",
            None,
        )
    })?;

    memory
        .write(&mut *store, ptr_usize, input_bytes)
        .map_err(|_| {
            ExtensionError::invalid(
                "Extension WebAssembly memory write exceeded allocated bounds.",
                None,
            )
        })?;
    Ok((ptr_i32, len_i32))
}

fn read_packed_json(
    store: &Store<WasmHostState>,
    instance: Instance,
    packed: i64,
) -> Result<serde_json::Value, ExtensionError> {
    let bits = u64::from_ne_bytes(packed.to_ne_bytes());
    let ptr = usize::try_from(bits >> 32).unwrap_or(usize::MAX);
    let len = usize::try_from(bits & 0xFFFF_FFFF).unwrap_or(usize::MAX);

    if len == 0 || len > MAX_WASM_OUTPUT_BYTES {
        return Err(ExtensionError::invalid(
            "Extension WebAssembly module returned an empty or oversized response.",
            None,
        ));
    }

    let memory = instance.get_memory(store, "memory").ok_or_else(|| {
        ExtensionError::invalid("Extension WebAssembly module does not export memory.", None)
    })?;

    let mut out = vec![0_u8; len];
    memory.read(store, ptr, &mut out).map_err(|_| {
        ExtensionError::invalid(
            "Extension WebAssembly module returned an out-of-bounds memory slice.",
            None,
        )
    })?;

    serde_json::from_slice(&out).map_err(|e| {
        ExtensionError::invalid(
            "Extension WebAssembly module returned malformed JSON.",
            Some(redact_sensitive(&e.to_string())),
        )
    })
}

fn map_wasm_trap(err: &wasmi::Error) -> ExtensionError {
    let text = redact_sensitive(&err.to_string());
    if text.to_ascii_lowercase().contains("fuel") {
        ExtensionError::invalid(
            "Extension exceeded execution step limits and was stopped.",
            Some("execution budget exhausted".to_owned()),
        )
    } else {
        ExtensionError::invalid("Extension WebAssembly execution failed.", Some(text))
    }
}
