# Changelog

All notable changes to **RtMaga** are documented in this file.

## [1.0.0-release-beta] - 2026-12-09

### Fixed
- **Flex Share Modal Flicker & Motion Smoothness:** fixed single-frame backdrop opacity jumps and 3D flip snaps at open/close handoff in `flexCardMotion.ts`, replaced WebGL2 silhouette rendering with atomic GPU-composited DOM layers, aligned Pass 1/Pass 2 card bounds, kept blurred backdrop and editor chrome stable across morphs, deferred full-res palette sampling with caching, and removed expensive per-frame `filter: blur()` and inline bottom-sheet `backdrop-filter` passes on Android WebView.

## [4.1.2-beta.3] - 2026-12-05

### Changed & Removed
- **Android-Only Migration:** Migrated RtMaga strictly to an Android ARM64 (`arm64-v8a`) application built and tested via Android Studio.
- **Desktop Code & Asset Removal:** Removed desktop-only Rust modules (`window_bounds.rs`, `services/ai/nmt_opus.rs`, `crates/mangacore/src/source/headless.rs`, `src-tauri/src/main.rs`), unused desktop crates (`arboard`, `ort`, `chromiumoxide`, `futures`), Windows/macOS/iOS icons, MSI/NSIS/WiX bundle config, desktop CI job (`build-windows`), and desktop UI branches (fullscreen toggles, drag-and-drop overlays, wide collapsible sidebar, hover-only CSS, and global keyboard shortcut listeners).
- **Documentation & CI Alignment:** Rewrote `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `scripts/fetch-tier1-models.ps1`, and `.github/workflows/release.yml` exclusively for signed Android ARM64 APK builds and Android Studio development.

## [4.1.2-beta.2] - 2026-12-05

### Added & Changed
- **Unified Flex Share Card System:** replaced the legacy share card with a single unified `FlexCard` component and Canvas2D PNG export engine across 4 aspect-ratio groups (`4:3`/`3:4`, `1:1`, `16:9`/`9:16`, `2:3`/`3:2`), pinned top-right `RtMaga` badge, Vietnamese diacritic-safe 2-line title clamping, reading progress bar row, deterministic single-row tag cap with `+{N}` overflow pill, bottom-anchored review block with optional circular avatar, and unclipped Shadow `ON`/`OFF` export toggle; removed background color picker and animated Radiant GIF encoding paths across frontend, Rust backend, and Android plugin.
- **Adaptive Source Engine:** consolidated site resolution and chapter loading onto a unified learned `SiteProfile` pipeline (`0013_adaptive_site_profiles.sql`) with Android offscreen WebView extraction support and generic catalog/filter handling.

## [4.1.2-beta.1] - 2026-12-04

### Fixed
- **Android Release Build & Vulkan NDK Packaging:** fixed Gradle Kotlin DSL `ZipFile` shadowing in `app/build.gradle.kts`, synthesized NDK `SPIRV-HeadersConfig.cmake` and matched `Vulkan-Hpp` (`v1.3.275`) for `GGML_VULKAN=ON`, added runtime `dlsym` `vkGetPhysicalDeviceFeatures2` shim for Android API 24–28 compatibility, and enabled hidden visibility, `--exclude-libs,ALL`, `--icf=safe`, and `-Oz -flto=thin` on JNI control-plane targets so the signed ARM64 APK stays within the 50 MB AI footprint budget.

## [4.1.2-beta] - 2026-12-04

### Added & Improved
- **Cold-Boot Splash-to-Header Transition:** implemented a GPU-composited 60/120fps FLIP shared-element logo flight from centered splash into the responsive top-left header/sidebar logo slot, with dynamic safe-area measurement, backdrop dissolve, synced UI/wordmark reveal, first-frame theme/accent hydration, Android native splash backdrop matching, `prefers-reduced-motion: reduce` bypass, missing-target fallback, and bounded 2000ms failsafe.
- **Source Adapters & Parsing:** improved JP portal and API catalog adapters, URL detection, HTML/DOM chapter extraction, headless fallback handling, and host throttling.
- **Reader, Image Proxy & AI Pipeline:** hardened `img://` image proxy handling, chapter-load race cancellation, reader/magnifier/flex-card behavior, AI translation scheduler and Tier-2 llama runtime/JNI bridge, and Android lifecycle/notification plugins.
- **Localization & Tests:** expanded V5–V10 locale dictionaries and added unit tests covering splash transitions, chapter-load race safety, AI scheduling, flex-card rendering, depth carousel math, and i18n purity.
- **Release CI:** updated `.github/workflows/release.yml` to mark hyphenated prerelease tags (e.g. `v4.1.2-beta`) as GitHub prereleases (`--prerelease`) and configured numeric WiX MSI version mapping for SemVer prerelease compatibility.

## [4.1.1] - 2026-12-03

### Added & Improved
- **Network & Source Engine:** hardened HTTP client with canonical in-flight dedup/cancellation, bounded backoff with jitter, and platform-aware `Referer`/`Origin`/`User-Agent` resolution for JP portals and major catalogs; expanded parser filters, metadata extraction, and per-site adapters.
- **AI Translation:** refined dual-engine (GG Translate / local) pipeline, Tier-2 model downloader, ONNX Tier-1 runtime, 3-stream context, and reader AI overlay/pill controls.
- **Library & Reader:** improved catalog/image caching and image-proxy protections, flex-card and reader polish, source manager, random manga, and web-filter UI.
- **i18n & Tests:** expanded locale dictionaries, added a tag/link spam sanitizer, and new `i18nPurity` / `webFilter` unit tests.
- **CI:** fixed Windows OCR asset handling and Android SDK/Java 21 build setup; added release dispatch workflow.

## [3.3.0] - 2026-11-27

### Added & Improved
- **Hybrid 2-Tier On-Device AI Manga Translation & Speech-Bubble Detection:**
  - **Tier 1 (`Lite`, bundled):** On-device `PP-OCRv6_tiny` ONNX detection/recognition (with Android ML Kit translation & Windows ONNX DirectML/CPU fallback), kept strictly under the 35 MB bundle budget and verified with SHA-256 checksums.
  - **Tier 2 (`Qwen3-VL-2B`, optional download):** User-initiated download (`Qwen3-VL-2B-Instruct-IQ4_XS.gguf` + `mmproj-Qwen3VL-2B-Instruct-Q8_0.gguf`) with verified SHA-256 digests, Vulkan GPU / CPU offload, `n_ctx=2048`, Flash Attention, Q8_0 KV cache, stateless per-page KV reset, and immediate hard-unload + transient AI cache purge on disable, reader exit, or app exit.
  - Added Reader AI overlay, floating AI control pill, first-use model choice modal, Settings -> Translation Model management panel, and Android native `ai-runtime` plugin + NDK JNI bridge.
- **Persistent Cover Store:**
  - Manga covers are now stored in `<data_dir>/covers/<xx>/<sha256>` keyed by canonical URL, shared across Home, Sources, Bookmarks, and History, and immune to LRU page-cache eviction and cache clears.
- **Fail-Fast Backup & Layout Classification:**
  - Hardened `.rtmaga` and `.tachibk` backup/import flows with stricter validation and layout classification migration (`0009_layout_classification.sql`).
- **3D UI, Motion System & Accessibility:**
  - Refined 3D depth carousel math, GPU-friendly adaptive motion system, hero transitions, brand logo component, and reader accessibility controls.

## [2.5.2] - 2026-11-25

### Fixed
- Refined update and installation run guards to always release duplicate-run locks on every exit path.
- Refined image cache hit tracking and single-flight prefetch guards for more reliable cover caching and cleanup.

## [2.5.1] - 2026-11-24

### Fixed
- Android release APKs are now signed with the maintained local release keystore and verified before distribution. This fixes the invalid unsigned APK packaging in v2.5.0 that HyperOS rejected with package parsing/packageInfo errors.

## [2.5.0] - 2026-11-24

### Added & Improved
- **Universal Source Compatibility & Failure Recovery Engine:**
  - Multi-strategy extraction pipeline combining Strategy A (adaptive HTML with `<img>`, `<picture><source srcset>`, `<amp-img>`, inline CSS `background-image`, and 17+ lazy-loading attributes), Strategy B (optional desktop headless browser rendering), Strategy C (embedded `#__NEXT_DATA__`, JSON-LD, preloaded JSON arrays, and reader script state), Strategy D (versioned panic-isolated site adapters), and Strategy E (user-authenticated browser session cookies without storing credentials or bypassing DRM/CAPTCHA/paywalls).
  - Expanded URL/HTML classification distinguishing homepages, catalog pages, search pages, series pages, chapter pages, login/session-expired gates, verification gates, paywalls, geo/DRM restrictions, and unrelated non-comic pages with confidence scoring.
  - Pure-Rust binary image header inspection across JPEG, PNG, WebP (`VP8`/`VP8L`/`VP8X`), GIF, BMP, and AVIF payloads, rejecting empty, truncated, disguised HTML/SVG, and 1x1 tracking payloads.
  - 27-code diagnostic error taxonomy (`SourceDiagnosticReport` + expandable `SourceDiagnosticCard` with sanitized report copy and one-click verification/browser sign-in/network settings recovery), plus automatic cancellation of stale chapter requests during rapid navigation.
- **Lightweight UI Customization (Independent Light & Dark Accent Colors):**
  - Separate configurable primary/accent color palettes and custom hex color pickers for Light mode and Dark mode, persisted independently in SQLite settings.
  - WCAG contrast-aware foreground calculation (`--accent-fg`) applied across navigation highlights, switches, range sliders, action buttons, and badges with memoized CSS updates.
- **Customizable Navigation Destination Order:**
  - Reorder **Home**, **Bookmarks**, **History**, and **Settings** in **Settings → General → Navigation order** using accessible Move Up / Move Down and Reset controls.
  - Synced dynamically across desktop sidebar and mobile bottom navigation while preserving routing, badges, quick-resume history behavior, and back navigation.
- **Android Landscape Settings & Viewport Fix:**
  - Synchronized `--app-height` with `window.visualViewport` resize and `MainActivity` IME layout requests to prevent stale portrait viewport constraints after horizontal rotation.
  - Wrapped settings header tab pills cleanly at medium/landscape widths, removed height-trapping nested scroll containers on mobile/landscape, and tuned safe-area/IME bottom clearance so all settings remain scrollable via natural vertical touch swipe.
- **Source-Available Copyright & Third-Party License Documentation:**
  - Added custom `LICENSE` (RtMaga Source-Available License v1.0, explicitly non-OSI Open Source), `COPYRIGHT.md`, `NOTICE` (including MPL-2.0 Section 3.3 Larger Work disclosures), `CONTRIBUTING.md`, `THIRD-PARTY-LICENSES.md`, and `README.md` distribution/license links.
