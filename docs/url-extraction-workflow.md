# URL Image Extraction Workflow

## 1. Scope and Invariants

- All pipeline constants are defined exclusively in `crates/mangacore/src/pipeline/constants.rs`. None are read from user settings, runtime configuration, environment variables, or feature toggles.
- Frozen adapters (`url_to_manga` and `url_to_source`) remain outside this orchestration layer and are never modified for extraction logic.
- No copyrighted comic hostnames, sample URLs, or site-specific selectors appear in extraction code, logs, notifications, or UI.
- Logs redact sensitive URL query parameters and tokens using `redact_url_for_diagnostics`.
- UI surfaces and notifications display only app manga titles and app chapter names.

## 2. Five-Layer Chapter Extraction Cascade

The orchestrator (`crates/mangacore/src/pipeline/extractor.rs`) runs up to `MAX_RETRY_ROUNDS` (3) outer rounds with rotating User-Agent strings and increasing backoff (`RETRY_BACKOFF_MS`). Within each round, layers execute strictly in order 1 to 5 and stop at the first layer that satisfies all validation criteria.

### Access Gate Pre-Check (Before Layer Processing)

- Entry condition: HTTP GET of the chapter URL with current round User-Agent, Referer equal to chapter URL, and available session cookies.
- Checks: HTTP 401 or password login wall returns `LoginRequired`; HTTP 402 or paywall markers return `PaidContent`.
- Transition: Immediately aborts without retrying or caching. Login-gated and paid content are unsupported.

### Early Canvas Hint Pre-Check

- Entry condition: Static HTML contains `<canvas` or script tokens `getContext(` or `drawImage(`, and offscreen WebView is available.
- Checks: Runs Layer 4 offscreen probe before accepting Layer 1-3 results.
- Transition:
  - Cross-origin iframe detected: logs redacted URL and transitions immediately to Layer 5 (`WebViewOnly`, label `"WebView, no offline"`).
  - Story canvas count >= 1 and story image count < story canvas count: enters Canvas Mode (`CanvasModeRequired`).
  - Otherwise proceeds with Layer 1 to 4 order.

### Cached Structural Rule Order

- Only `https` URLs are eligible for structural rule caching (`crates/mangacore/src/pipeline/rule_cache.rs`, SQLite table `structural_rule_cache`).
- Cache key is `SHA-256(url_path_shape, sorted_query_keys, compact_dom_skeleton, layout_hint)`. Hostnames are excluded. The cache is backend-only and never exposed to frontend IPC.
- On round 0, if a cached winning layer (1 to 4) exists, that layer is tried first, followed by remaining layers in ascending order. If the cached layer fails validation, its rule entry is invalidated.

### Layer 1: Static HTML

- Entry condition: Chapter HTML fetched successfully.
- Checks: Parses `img` (`data-src`, `data-original`, `data-lazy-src`, `data-url`, `src`, `srcset`, `data-srcset`), `picture source`, inline `style` `background-image`, and `noscript` `img` tags. Resolves relative URLs against chapter URL. Applies rule-based filtering and ordering.
- Success criteria: Downloaded candidates pass image validation, cover-only check, and reasonable page count check.
- Transition: Empty candidates, identical failed signature from an earlier round, cover-only result, or decode failure moves to Layer 2.

### Layer 2: Embedded Data (JSON / Script)

- Entry condition: Layer 1 failed or produced no valid pages.
- Checks: Inspects `<script>` bodies (unescaping `\/`), parsing JSON payloads recursively for image URLs and extracting quoted image URLs from inline script blocks. Applies rule-based filtering and ordering.
- Success criteria: Same validation, cover-only, and page-count criteria as Layer 1.
- Transition: Failure moves to Layer 3.

### Layer 3: Hidden API

- Entry condition: Layer 2 failed.
- Checks: Discovers same-origin JSON/API endpoints from `data-api`, `data-chapter-api`, `data-pages-url`, `link[type="application/json"]`, and script endpoint patterns. Fetches endpoints with Referer, User-Agent, and cookies, then parses JSON responses recursively for image URLs. Applies rule-based filtering and ordering.
- Success criteria: Same validation, cover-only, and page-count criteria.
- Transition: Failure moves to Layer 4.

### Layer 4: Offscreen WebView JS Render (Non-Canvas)

- Entry condition: Layers 1 to 3 failed (or early canvas hint triggered).
- Checks:
  1. Loads chapter URL in the single hardened offscreen WebView, waits for load and network settle.
  2. Scrolls incrementally from top to bottom to trigger lazy-loading; at each step waits for visible `img` elements (`complete`, `naturalWidth > 0`, `decode()`).
  3. Stops scrolling when document height does not increase for `SCROLL_NO_GROWTH_CHECKS` (3) consecutive checks.
  4. Collects visible `img`, `picture`, computed `background-image`, `data-src`, `srcset`, `noscript` items (including same-origin iframes) and sorts strictly by visual coordinates `(top, left)`, not DOM order.
  5. Uses WebView cookies and Referer for native download, or fetches one-time-token / `blob:` image bytes directly inside the page context (`inPageBlobs`).
  6. Evaluates story canvases vs story images. If cross-origin iframe is present, routes directly to Layer 5. If canvas mode applies, hands off to Canvas Pipeline (Section 3).
- Success criteria: Same validation, cover-only, and page-count criteria.
- Transition: Failure completes the current round and either starts the next retry round or falls back to Layer 5.

### Layer 5: Direct WebView Reader (Final Fallback)

- Entry condition: All retries (3 rounds across Layers 1 to 4) exhausted, or Canvas Mode falls back to C3.
- Behavior: Opens original chapter URL in the visible direct WebView reader without extracting image files. Displays `"WebView, no offline"` indicator. Saves reading history by chapter URL. Never writes to `structural_rule_cache`.
- Error log: Logs redacted chapter URL and final failure detail before transitioning to Layer 5.

### Rule-Based Image Filter and Validation

- Filter (`crates/mangacore/src/pipeline/image_filter.rs`) drops non-story images:
  - 1x1 pixels, tiny dimensions, extreme banner/strip aspect ratios, lazy-load placeholders (`blank.gif`, `loading`, `spacer`, `pixel`).
  - Elements outside the main content container when main content candidates exist.
  - Identical URLs repeated across multiple positions.
  - Filenames, classes, IDs, or alt attributes containing junk tokens (`banner`, `logo`, `avatar`, `ads`, `icon`, `badge`, `emoji`, `sponsor`, `watermark`).
  - Borderline items are kept and logged.
- Ordering: Visual `(top, left)` coordinates when available; otherwise numeric ordering extracted from URL filenames, falling back to DOM order.
- Download and decode checks: Sends chapter Referer, rotating User-Agent, session cookies, follows redirects, enforces bounded concurrency (`MAX_CONCURRENT_IMAGE_DOWNLOADS = 4`). Rejects non-image Content-Type, empty/tiny payloads (`< MIN_VALID_IMAGE_BYTES`), undecodable files, and 1x1/hotlink placeholders. Failed images retry once with origin Referer.
- Cover-only and series overview detection:
  - Series overview pages (chapter list links + cover metadata, no chapter pages) log clearly and return `SeriesOverviewPage` instead of returning cover art.
  - 1 to 2 images matching `og:image`/`twitter:image`, cover/thumbnail tokens, or cover dimensions are rejected as `CoverOnly` and advance to the next layer.
- Whole-chain retry memory: Each round records normalized failed image URLs and `(layer_number, candidate_list_hash)` signatures so later rounds skip already-failed URLs and identical failing candidate sets. Rules are persisted to `structural_rule_cache` only after a round passes all criteria.

## 3. Canvas Extraction Pipeline (C1, C1b, C2, C3)

Priority order: `C1` -> `C1b` -> `C2` -> `C3` (Layer 5). Neither `drawImage`, `getImageData`, `toDataURL`, nor `toBlob` is ever hooked.

### Canvas Detection

- Runs in Layer 4 offscreen WebView after page load and lazy-load scrolling.
- Story canvas criteria: visible, not a small fixed overlay, width >= `STORY_CANVAS_MIN_WIDTH_RATIO` (0.3) of viewport width, height >= `STORY_CANVAS_MIN_HEIGHT_PX` (200), inside main content container and current chapter container (preventing infinite-scroll leakage from adjacent chapters).
- Canvas mode activates when story canvas count >= 1 and story image count < story canvas count.
- Mixed pages: story images and story canvases merge into one visual list sorted by `(scrollY + rect.top, left)`. Images use standard download; canvases use C1 -> C1b -> C2.
- Same-origin iframes are traversed recursively. Cross-origin iframes bypass C1, C1b, and C2 and route directly to C3 with a warning log containing the redacted URL.

### C1: Direct Pixel Read

- Entry condition: Canvas mode active (or cached hint failed and restarted from C1).
- Per-canvas execution when scrolled into viewport:
  1. Stability wait: two consecutive samples spaced by `SETTLE_INTERVAL_MS` (150 ms) must share the same pixel hash, up to `SETTLE_MAX_WAIT_MS` (3000 ms).
  2. Blank check: transparent or uniform single-color canvases retry up to `BLANK_RETRY` (3) times; persistent blank fails C1 with reason `blank`.
  3. Pixel read: prefers `toBlob`, falls back to `toDataURL` at native `canvas.width x canvas.height`. Encodes PNG; switches to WebP quality 0.95 if PNG exceeds 5 MB.
  4. Vertical slicing: canvases taller than `MAX_SLICE_HEIGHT_PX` (4096 px) are sliced via an offscreen temporary canvas in top-to-bottom order.
  5. Reused canvas handling: accepts a new frame when hash changes; deduplicates only when same element key produces the exact same consecutive hash.
  6. Transfer: reads bytes from WebView in `TRANSFER_CHUNK_BYTES` (262144 bytes) chunks via a random single-use closure handle and writes directly to temp files without buffering whole images in RAM or exposing a broad JS bridge.
  7. Ordering and caps: pages are ordered by capture coordinate `scrollY + rect.top`. Stops and logs if `MAX_PAGES_PER_CHAPTER` (300) or `MAX_CAPTURE_SECONDS` (120 s active time, excluding pause) is exceeded; uncaptured pages count as failed.
- Failure reasons driving next step:
  - `tainted`: `SecurityError` or null `toBlob`/`toDataURL` -> eligible for C1b.
  - `blank`: remains blank after `BLANK_RETRY` attempts -> eligible for C1b (WebGL drawing buffer).
  - `other`: virtualized canvas, OffscreenCanvas, worker source, cap exceeded, or transfer error -> skips C1b and goes straight to C2.

### C1b: Minimal Two-Hook Reload

- Entry condition: At least one canvas failed C1 with reason `tainted` or `blank`, `reloads_used < HOOK_RELOAD_MAX` (1), target origin is `https`, and `WebViewFeature.DOCUMENT_START_SCRIPT` is supported. If unsupported or non-https or only `other` failures exist, skips C1b, logs the reason, and proceeds to C2.
- Scope: Hooks and interception exist strictly for this single offscreen reload on the target `https` origin, never during normal Layers 1-4 or C3.
- Exact two hooks (each wrapped in `try/catch`, failing silently to original implementation):
  1. Image CORS: sets `crossOrigin = 'anonymous'` before `src` assignment (`HTMLImageElement.prototype.src` setter, `setAttribute('src', ...)`, `window.Image`, dynamic `createElement('img')`) only when `crossOrigin` is not already set.
  2. WebGL buffer retention: wraps `HTMLCanvasElement.prototype.getContext` for `'webgl'`, `'webgl2'`, `'experimental-webgl'` to merge `preserveDrawingBuffer: true` while preserving all other context attributes.
- Request interception (`shouldInterceptRequest`): intercepts only `GET` image requests, re-fetches natively with WebView cookies, page Referer, WebView User-Agent, redirect following, `INTERCEPT_FETCH_TIMEOUT_SECONDS` (20 s), and `INTERCEPT_MAX_IMAGE_MB` (20 MB) bounded streaming without full RAM buffering. Returns `WebResourceResponse` with `Access-Control-Allow-Origin` set to page origin and `Access-Control-Allow-Credentials: true`. Returns `null` on error or non-image so WebView handles normally. Never spoofs non-image responses and never logs token URLs.
- Execution: Re-runs C1 strictly for the previously failed canvas indices without regressing progress or duplicating saved pages. Does not attempt descrambling. Out-of-scope cases (`fetch` + `createImageBitmap`, worker canvases, POST/one-time-token images) proceed to C2.

### C2: WebView Bitmap Capture and Coordinate Stitch

- Entry condition: Canvases that failed both C1 and C1b (or skipped C1b).
- Setup: Offscreen WebView keeps real layout dimensions (never `display:none` or `0x0`) while invisible (`alpha = 0`, non-touchable, non-focusable). Injects temporary CSS hiding `fixed`/`sticky` elements that do not contain the target canvas, restoring them after capture.
- Capture:
  1. Scrolls to canvas and waits for two identical consecutive bitmap fingerprints.
  2. Draws view to `Bitmap` and crops the exact intersection of canvas rect and viewport.
  3. Canvases taller than viewport are captured in bands with `SCROLL_OVERLAP_RATIO` (0.1) overlap and stitched strictly by absolute coordinates (no visual feature matching), then sliced if taller than `MAX_SLICE_HEIGHT_PX`.
  4. Blank, uniform, or duplicate frames retry up to `BLANK_RETRY` times before failing C2 for that canvas.
- Background policy: C1 and C1b continue in background. When the app is backgrounded during C2, C2 pauses with status `"waiting for app"` for up to `BACKGROUND_PAUSE_MAX_MIN` (10 minutes) before marking the job `interrupted`.
- Logging: Every captured page logs resolution, byte size, and capture method (`C1`, `C1b`, or `C2`).

### Chapter Canvas Policy and C3 Fallback

- Within a single extraction round, canvases in one chapter may mix `C1`, `C1b`, and `C2` results (C1 -> C1b -> C2 transitions do not count as a new retry round).
- If any single canvas fails all three methods (C1, C1b, C2) or exceeds capture caps, the entire chapter transitions to C3 (Layer 5 direct WebView).
- On chapter success (C1, C1b, or C2), `structural_rule_cache` stores the winning `CanvasMethodHint` so future chapters with the same structural key jump straight to that method. If a hinted method fails or produces invalid output, the rule is invalidated and extraction restarts from C1. C3 never writes to `structural_rule_cache`.

## 4. Backend Job Runner, Offscreen WebView, and Notifications

### Job Persistence and Queueing

- Stored in SQLite table `extraction_job` (`0026_extraction_jobs_and_notifications.sql`): `job_id`, `chapter_key` (app chapter identity `{manga_id}:{chapter_dir}`, never raw URL), `kind` (`explicit` or `prefetch`), `state` (`queued`, `running`, `paused`, `ready`, `webview_only`, `failed`, `interrupted`, `cancelled`), `is_canvas`, `pages_saved`, `pages_total` (nullable), `notify_on_done`, `error_code`, `status_detail`, `created_at`, `updated_at`.
- Frontend interacts strictly via Tauri commands (`start_chapter_extraction`, `cancel_chapter_extraction`, `set_extraction_notify_on_done`, `get_extraction_job_status`, `list_active_extraction_jobs`, `check_chapter_ready_for_read`) and events (`extraction-job-progress`, `extraction-job-done`, `extraction-job-failed`).
- Rules:
  - At most one active job per `chapter_key`. Duplicate requests join the active job; explicit requests promote an active prefetch job to explicit.
  - Single worker using a single hardened offscreen WebView. Explicit jobs always run before prefetch; an explicit enqueue requests preemption of a running prefetch at the next checkpoint and requeues the prefetch.
  - Explicit queue accepts up to `MAX_QUEUED_EXPLICIT_JOBS` (5) queued jobs and returns a clear error when full.
  - Writes to a per-job temp directory under `cache/extract_tmp/{job_id}`, validates every file decodes and page count is non-empty, performs atomic rename into the chapter folder, then marks DB state `ready` and creates/updates the Notifications entry. Cancel or failure deletes the temp directory.
  - Startup recovery removes orphan temp directories and marks leftover active jobs `interrupted` (explicit jobs create an `"Interrupted, tap to retry"` Notifications entry; prefetch jobs drop silently; jobs never auto-restart after reboot).
  - Storage guard checks `>= MIN_FREE_STORAGE_MB` (200 MB) before starting and before publish; low storage stops, cleans temp files, and reports `"storage low"`.
  - Network loss pauses with `"waiting for network"` for up to `NETWORK_WAIT_MAX_SECONDS` (90 s), resuming on reconnect or failing retryably on timeout.
  - Explicit jobs run under foreground service `DownloadKeepAliveService` (`foregroundServiceType="dataSync"`). Prefetch runs in-process without foreground service or notifications.

### Single Hardened Offscreen WebView

- Lazily created on the main thread, reused across non-hooked jobs, destroyed after 30 seconds idle.
- Attached invisible (`alpha = 0`, non-clickable, non-focusable, `FOCUS_BLOCK_DESCENDANTS`, excluded from accessibility) while preserving real layout geometry.
- Mutes audio/video, disables autoplay (`mediaPlaybackRequiresUserGesture = true`), blocks popups and `window.open`, cancels `alert`/`confirm`/`prompt`/`beforeunload`, denies file chooser and geolocation/camera/mic permissions, ignores downloads, and blocks external URI schemes (`intent://`, `market://`, custom schemes) and ad redirects.
- Handles `onRenderProcessGone` by recreating the WebView and resuming up to `RENDERER_RESTART_MAX` (1) time before failing.
- Shares `CookieManager` with the direct WebView reader.

### Progress Screen and Notifications Flow

- Progress overlay (`CanvasProgressOverlay.svelte`) appears only after a chapter is classified as canvas; standard chapters retain their existing flow.
- Displays manga title, chapter name, `"Saving canvas pages X/Y"` or `"Scanning"`, monotonic progress bar, `"Finish in background"`, and `"Cancel"` (requiring confirmation).
- `"Finish in background"` and Android system Back dismiss the overlay, keep the job running, and set `notify_on_done`. Rotation, theme change, tab switch, and backgrounding never cancel the job.
- Ongoing system progress notification uses low-priority channel `rtmaga_download_channel`, updates at most once per `PROGRESS_UPDATE_MIN_INTERVAL_MS` (1000 ms), includes progress bar, Cancel action, and tap-to-reopen progress screen.
- On completion after atomic rename:
  1. Always upserts exactly one in-app Notifications entry per `chapter_key` (`Ready`, timestamp, unread marker), capped at `NOTIFICATION_LIST_MAX` (100) by pruning oldest read entries first.
  2. If user remained on the progress screen, transitions automatically to the Notifications drawer without system alert or auto-opening the reader.
  3. If user selected Finish in background, emits default-priority system notification `"Chapter ready, tap to read"` (`rtmaga_chapter_ready`) whose tap opens the Notifications drawer without hijacking active work.
  4. Tapping an entry marks it read and opens the reader at saved history position or page 0. If cached files were removed, shows `"is no longer available"` with a re-download action without crashing.
  5. Failed or interrupted items show Retry, plus `"Open in WebView"` when canvas extraction failed.
  6. Missing `POST_NOTIFICATIONS` on Android 13+ never crashes or blocks extraction; displays a one-time dismissible hint on the progress screen while in-app Notifications continues working.

## 5. Foreground Reader Prefetch Window

Definitions: `C0` is the open chapter; `C+1` and `C-1` are immediate neighbors in the app's current chapter list order (`ORDER BY idx ASC`, never parsed chapter numbers). Finished reading `C0` means reaching scroll ratio >= `READ_FINISH_RATIO` (0.95), measured both in the native reader and via WebView scroll events for C3 chapters.

1. On opening `C0`, if `C+1` exists and is not `ready`, enqueue prefetch for `C+1`.
2. When `C+1` becomes `ready` (or was already `ready`, or does not exist), if `C0` is not finished and `C-1` exists and is not `ready`, enqueue prefetch for `C-1` (at most once per `C0` reading session).
3. Never prefetch `C+2`, `C-2`, or farther. When `C0` changes, recompute window `{C-1, C0, C+1}` and cancel prefetch jobs outside the window (stopping at checkpoint and deleting temp files). Explicit jobs are never cancelled by window changes, and already-ready chapters are never deleted.
4. If `C0` reaches `READ_FINISH_RATIO` before `C+1` finishes, `C+1` continues to completion and `C-1` is not triggered.
5. Prefetch runs strictly while the reader is in foreground; backgrounding pauses prefetch and foregrounding resumes it. Prefetch emits no system notifications, no Notifications drawer entries, no navigation changes, and starts no foreground service.
6. Prefetch failures retry up to `PREFETCH_RETRY_MAX` (1) time after backoff, then stop silently as `failed`. Opening that chapter explicitly runs the normal explicit flow.
7. Adjacent chapters requiring C3 record state `webview_only` with no retry and no extracted files.
8. Navigating to `C+1` while its prefetch is running joins and promotes that job to explicit, displays `"preparing next chapter"`, and offers `"Open in WebView"` once after a wait timeout.
9. Jumping to a distant chapter from chapter list, history, or Notifications recomputes `{C-1, C0, C+1}` around the new `C0` and applies Rule 3.
10. Last chapter (no `C+1`) triggers `C-1` immediately; first chapter (no `C-1`) skips `-1`.
11. Dynamic chapter list updates are respected by always resolving neighbors from the current list when opening `C0` without assuming contiguous numbering.
