# Changelog

All notable changes to **RtMaga** are documented in this file.

## [1.1.0] - 2026-12-31

### Added & Changed
- **Initial Public AGPL-3.0 Release:** Licensed under the GNU Affero General Public License v3.0 only (`AGPL-3.0-only`) with Section 7 additional terms in `NOTICE` (`7(b)` attribution preservation and `7(e)` trademark non-grant).
- **Android ARM64 Offline-First Manga Reader:** Native Tauri 2 + Rust + Kotlin + Svelte 5 reader targeting Android 7.0+ (`arm64-v8a`, `minSdk 24`, `compileSdk 37`) with zero servers, zero accounts, and zero telemetry.
- **Universal Extraction & Source Engine:** 5-layer URL and canvas extraction pipeline with API Layer 0, adaptive site profiles, cover engine, public extension index URL extraction, catalog browsing/filtering, multi-source search, and manual HTTPS WebView login support.
- **In-App Page Translation:** Built-in manga page translation supporting online providers, optional on-demand offline models (`NMT Fast`, `Qwen3-0.6B`, `Hy-MT3-1.8B`), local servers, and custom external AI APIs without bundling weights in the APK.
- **Offline Archives, Backup & Sync:** Local import for `.cbz`/`.zip`, `.cbr`/`.rar`, `.cb7`/`.7z`, `.cbt`/`.tar`, `.epub` (image-based), `.pdf`, and image folders; `.rtmaga` backup/restore, encrypted local Wi-Fi Sync, and Flex Share Card export.
- **Background Updates, Battery Saver & Privacy Networking:** Scheduled chapter update checks via Android WorkManager, adaptive battery saver mode, DNS-over-HTTPS, fail-closed HTTP/HTTPS/SOCKS5 proxy routing, SSRF protection, and 7-language UI localization.
