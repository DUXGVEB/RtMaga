# RtMaga

> **100% Serverless, Offline-First Android Manga Reader** — built with **Rust**, **Tauri 2**, **Svelte 5**, **Kotlin**, and **SQLite WAL** strictly for **Android ARM64 (`arm64-v8a`)**.
> Zero backend server • Zero cloud database • Zero accounts • Zero telemetry.

## Architecture

- **Platform:** Android-only (`minSdk 24`, `compileSdk 37`, `arm64-v8a`), developed and debugged in **Android Studio** (`src-tauri/gen/android/`).
- **Core Scraping (`crates/mangacore/`):** Pure-Rust domain-agnostic URL resolver, adaptive site-profile engine, structured/HTML parsers, DoH/proxy networking, and Tier 3 `Tier3BrowserBackend` trait.
- **App Runtime (`src-tauri/src/`):** Tauri 2 mobile Rust library (`cdylib`/`staticlib`/`rlib`), SQLite WAL persistence (`sqlx`), HMAC-signed `img://` image proxy, bounded disk/RAM LRU cache, offline multi-format comic reader (`.cbz`/`.cbr`/`.cb7`/`.cbt`/`.epub`/`.pdf`), `.rtmaga`/`.tachibk` backups, LAN Wi-Fi sync, extension runtimes (`JVM/DEX`, `WASM`, `JS`, `Lua`, `HTTP Manifest`), and on-device AI translation orchestration.
- **Native Android Bridge (`src-tauri/gen/android/`):** Kotlin plugins (`MainActivity`, `DeviceEnvPlugin`, `AiRuntimePlugin`, `ApkInstallerPlugin`, `ExtensionRuntimePlugin`, `FlexSharePlugin`, `OffscreenWebViewPlugin`, `ReadingProgressPlugin`, `ReadingProgressActionReceiver`, `TaskRemovedCleanupService`) + C++/CMake JNI bridge (`llama_mtmd_jni.cpp`) with Vulkan/CPU acceleration.
- **Frontend (`ui/`):** Mobile-first Svelte 5 (runes) + TypeScript + Tailwind CSS 4 compiled via Vite into `ui/dist`.

## Features

- **Universal Link & Multi-Source Discovery:** Paste a public series, chapter, or catalog URL or search across saved sources. A domain-agnostic extraction cascade learns site profiles, resolves lazy and script-embedded image paths (including relative CDN URLs), and uses an offscreen Android WebView fallback when static HTML is insufficient.
- **Adaptive Mobile Reader:** Continuous Webtoon and horizontal spread modes (`1–8` pages, LTR/RTL), double-tap & pinch zoom, one-handed ergonomics, display cutout/IME safe-area handling, orientation lock, immersive system bars, and reading-progress notifications.
- **On-Device AI Translation:** Bundled Tier 1 `PP-OCRv6_tiny` ONNX (XNNPACK/NNAPI) + ML Kit offline translation, plus optional user-downloaded Tier 2 `Qwen3-VL-2B` GGUF via native Android JNI (`llama.cpp` Vulkan/CPU) with instant unload and cache purge.
- **Local Comics, Backups & Sharing:** Import offline archives/folders/PDFs/EPUBs, export/restore `.rtmaga` backups via Android SAF, import `.tachibk` backups, sync over local Wi-Fi (QR/PIN), and share rendered Manga Flex Cards via Android `MediaStore` / share sheet.
- **Privacy & Networking:** RFC 8484 DNS-over-HTTPS (`DoH`), HTTP/HTTPS/`socks5h://` proxy routing with fail-closed validation, SSRF protection, and automatic transient chapter-page cleanup.

## Important Limitations

- **Public Pages Only:** Public chapters are preferred and page images load automatically as you read. Login-required pages, paid/VIP chapters, verification walls, and DRM-protected image flows are treated as access gates; RtMaga does not bypass them.

## Downloads

Signed **Android ARM64 (`.apk`)** releases are published on [GitHub Releases](https://github.com/DUXGVEB/RtMaga/releases).

## Build & Test in Android Studio

### Prerequisites

- **Rust 1.92+** with target `aarch64-linux-android` (`rustup target add aarch64-linux-android`)
- **Node.js 20+**
- **Android Studio** with JDK 21, Android SDK (`compileSdk 37`, `build-tools;36.0.0`), NDK `28.2.13676358`, and CMake `3.22.1`

### Setup & Verification

```powershell
npm install
npm --prefix ui install
.\scripts\fetch-tier1-models.ps1            # Populate Android Tier 1 ONNX assets
npm run ui:check                            # Svelte + TypeScript typecheck
npm run ui:build                            # Build Vite production bundle (ui/dist)
cargo test -p mangacore                     # Pure-Rust offline parser & engine tests
npm run android:dev                         # Launch live Tauri Android dev session
npm run android:build                       # Build signed Android ARM64 APK
```

To debug in **Android Studio**, start `npm run android:dev` (or run `npx tauri android build --target aarch64 --debug --apk` for a debug ARM64 APK; on Windows hosts without a host Vulkan shader toolchain, set `RTMAGA_ANDROID_VULKAN=OFF`) and open `src-tauri/gen/android/`. Gradle invokes `npm run -- tauri android android-studio-script` via `buildSrc` automatically. See [ANDROID-SIGNING.md](ANDROID-SIGNING.md) for local release keystore configuration.

## License

`Copyright (c) 2025-2026 RtMaga (DUXGVEB). All rights reserved.`

**RtMaga is source-available — NOT OSI Open Source.** Subject to the **RtMaga Source-Available License v1.0**:

- [LICENSE](LICENSE) · [COPYRIGHT.md](COPYRIGHT.md) · [NOTICE](NOTICE) · [CONTRIBUTING.md](CONTRIBUTING.md) · [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md) · [CHANGELOG.md](CHANGELOG.md)
