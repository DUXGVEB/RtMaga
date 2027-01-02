<div align="center">

<img src="docs/assets/banner.svg" alt="RtMaga banner" width="100%" />

<br />
<br />

<a href="https://github.com/DUXGVEB/RtMaga/releases/latest"><img src="docs/assets/badge-android.svg" alt="Android 7.0+ ARM64" /></a>
<a href="LICENSE"><img src="docs/assets/badge-license.svg" alt="License AGPL-3.0-only" /></a>
<a href="#benchmarks"><img src="docs/assets/badge-size.svg" alt="APK 36.5 MB" /></a>
<a href="#in-app-translation"><img src="docs/assets/badge-ai.svg" alt="Offline AI Translate" /></a>
<a href="#install-with-obtainium"><img src="docs/assets/badge-obtainium.svg" alt="Obtainium Ready" /></a>

<p>Offline-first Android (ARM64) manga and comic reader built with Rust, Tauri 2, Kotlin, Svelte 5, and SQLite.<br />No accounts, no cloud servers, no ads, and no telemetry.</p>

<p>
  <a href="https://github.com/DUXGVEB/RtMaga/releases/latest"><strong>Download APK</strong></a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#install-with-obtainium">Obtainium</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="https://github.com/DUXGVEB/RtMaga/discussions">Discussions</a>
</p>

</div>

## Overview

RtMaga is a 36.5 MB Android-only (`arm64-v8a`) reader for pasted manga/chapter links and local comic archives.

- Paste a series, chapter, or catalog URL (or share a link from your browser) to read directly without installing third-party binary `.apk` or `.wasm` extension packages.
- Parse public extension index links (`index.pb`, `index.min.json`, `index.json`, `sources.json`, `versioning.json`, `repo.json`) to extract plain website URLs, filter by language or rating, and save only the sources you want.
- Translate pages inside the reader using optional on-device offline models (`NMT Fast`, `Qwen3-0.6B`, `Hy-MT3-1.8B`), online providers, a local LAN server, or your own external AI API.
- Read local offline files: `.cbz`/`.zip`, `.cbr`/`.rar`, `.cb7`/`.7z`, `.cbt`/`.tar`, `.epub` (image-based), `.pdf`, and image folders.
- Export `.rtmaga` backups or sync libraries between two devices on the same network over encrypted Wi-Fi (paired by QR code or PIN).
- Built-in DNS-over-HTTPS, global or per-domain fail-closed proxy (`HTTP` / `HTTPS` / `socks5h://`), SSRF private-IP filtering, and automatic log redaction.
- Localized in 7 languages: English, Tiếng Việt, 中文, 日本語, Русский, 한국어, and ไทย.

## Quick Start

1. Download the signed `arm64-v8a` `.apk` from [GitHub Releases](https://github.com/DUXGVEB/RtMaga/releases/latest).
2. Install it on Android 7.0+ (allow installing unknown apps from your browser or file manager if prompted).
3. Open RtMaga, paste a link or import local comic files, and start reading.

### Install with Obtainium

You can track releases directly from GitHub with [Obtainium](https://github.com/ImranR98/Obtainium):

1. Open Obtainium and tap **Add App**.
2. Paste `https://github.com/DUXGVEB/RtMaga` into **App Source URL**.
3. Tap **Add**. Obtainium picks up the signed `arm64` APK from each release automatically.

RtMaga can also check GitHub Releases and install updates from **Settings -> System**.

## Usage

### Adding Manga and Sources

- **Direct links:** Paste a series, chapter, or catalog URL into RtMaga, or use Android's **Share** sheet from another app. A pre-adapter URL check blocks direct single-image or non-manga post URLs before fetching, while title-to-URL suggestions still work.
- **Website sources:** Paste a site URL into the **Sources** bar to save it, browse catalogs with web/tag filters, and search across saved sources.
- **Extension index URLs:** Paste a public extension repository URL or index link (`index.pb`, `index.min.json`, `index.json`, `sources.json`, `versioning.json`, `repo.json`) into **Sources** to extract external website URLs. Search by name or domain, filter by language and safety rating (`All`, `Safe`, `18+`), see which entries are already added, and import only the ones you select. Pasted index URLs are cached locally under **Extension URL History** so you can reopen them offline, refresh on demand, or delete them.

> [!NOTE]
> RtMaga only reads external website URLs from public extension indexes. It does not download or execute binary extension packages (`.apk`, `.aix`, `.wasm`, `.zip`, etc.) and does not bundle any third-party sources or extension URLs.

### Website Login (WebView)

For links that require an account on the website:

1. Tap **Continue** when the app prompts that sign-in is required.
2. Sign in manually inside the HTTPS-only in-app WebView, then tap **Done**.
3. RtMaga retries loading once using that session.

- RtMaga does not read or store passwords, does not inject scripts into login forms, and excludes session cookies/tokens from logs, bug reports, exports, QR codes, and backups.
- You can clear sessions per domain or globally in **Settings -> Network -> Web login sessions**.
- Some websites disallow automated tools and may restrict accounts; Google-only sign-in may be blocked in embedded WebView (`disallowed_useragent`). Unpurchased paid/VIP chapters are never bypassed.

### Reading and Library

- **Reader modes:** Continuous vertical scroll with Webtoon detection, configurable page gaps/margins, no-gap mode, left/right 1/3 edge tap for page turns, hold-to-scroll, hands-free auto-scroll, double-tap/pinch zoom, long-press center to save an image or set it as cover, and auto-append next chapter.
- **Library views:** Home, Sources, Bookmarks, History, Search, Notifications drawer, Hidden Manga, random manga picker (with genre filtering), scheduled or manual new-chapter checks, and a reading-progress notification (with privacy mode and session recovery).
- **Backup, Wi-Fi Sync, and Sharing:** Export/import `.rtmaga` backups (preview, select sections, Smart Merge or Overwrite), sync two devices over encrypted local Wi-Fi via QR or PIN, share links as QR codes, or export Manga Flex Cards.
- **Appearance:** System/Light/Dark themes, custom tab ordering, custom image or video backgrounds (crop, per-theme blur, video mute), one-handed mode, and Reduce Motion.

### In-App Translation

RtMaga supports manga page translation inside the reader across multiple languages using online providers, optional on-device offline models, local LAN servers, or custom external AI APIs.

Optional Google ML Kit OCR/translation modules are downloaded only on demand when selected in settings and are never bundled into the APK.

### Networking and Privacy

- No accounts, no cloud storage, and no telemetry.
- Built-in DNS-over-HTTPS (presets or custom profiles with latency checks and Android Private DNS status).
- Global or per-domain proxy (`HTTP` / `HTTPS` / `socks5h://`) with speed limits. If a configured proxy fails, RtMaga fails closed instead of falling back to your direct connection.
- SSRF protection blocking local/private network addresses.
- Bounded disk cache with per-source and per-manga inspection/clearing; temporary chapter pages are cleaned on exit.
- Diagnostic logs and bug report exports automatically redact sensitive URLs, cookies, and tokens.

## Benchmarks

Measured on a **Redmi Turbo 3** (Snapdragon 8s Gen 3, 12 GB RAM) using a 20-page sample chapter (10 speech bubbles per page).

### General Performance

| Metric | Measured Result |
| --- | --- |
| Signed APK size | `36.5 MB` (no AI models bundled) |
| Cold startup | `~0.3 s` |
| Open a manga link | `~2.3 s` |
| Load a 20-page chapter | `~2.0 s` (standard), `~2.5-2.9 s` (dynamic sites) |

### Offline AI Translation Speed

| Model | Optional Download | First Page | Next Pages |
| --- | --- | --- | --- |
| NMT Fast | `0.33 GB` | `~0.9 s` | `~0.8 s` |
| Qwen3-0.6B | `0.34 GB` | `~6.4 s` | `~1.7 s` (with NMT Fast), `~3 s` (alone) |
| Hy-MT3-1.8B | `1.83 GB` | `~11 s` (with NMT Fast), `~19 s` (alone) | `~2.3 s` (with NMT Fast), `~10.6 s` (alone) |

Keeping **NMT Fast** installed alongside **Qwen3-0.6B** or **Hy-MT3-1.8B** speeds up subsequent pages. Battery temperature rose `+3.5 °C` (`29 °C -> 32.5 °C`) across the test run.

### Memory Usage

| Workload | RAM Used |
| --- | --- |
| Browsing library | `~190 MB` |
| Reading a chapter | `~220 MB` (up to `~320 MB` in WebView) |
| Translating with NMT Fast | `~470 MB` |
| Translating with Qwen3-0.6B | `~1.2 GB` |
| Translating with Hy-MT3-1.8B | `~2.6 GB` (freed after 90 s idle) |

### Recommended Device Specs

| Usage / Model | Minimum | Recommended |
| --- | --- | --- |
| Reading only | Android 7.0+, 3 GB RAM, 300 MB free | Android 11+, 6 GB+ RAM, 1-2 GB free |
| NMT Fast | 3 GB RAM, 0.5 GB free | 4 GB+ RAM |
| Qwen3-0.6B | 4 GB RAM, 1 GB free | 6-8 GB RAM, mid-range or flagship SoC |
| Hy-MT3-1.8B | 6 GB RAM, 3.2 GB free | 8-12 GB RAM, flagship SoC (e.g. Snapdragon 8s Gen 3 / 8 Gen 2+) |

## Limitations

> [!IMPORTANT]
> Unpurchased paid/VIP chapters, geo-blocked/region-restricted content, verification walls, and DRM-protected images are treated as access gates and will not be bypassed. If a site is blocked in your region, try changing the built-in DNS-over-HTTPS provider, configuring a proxy in **Settings -> Network**, or using a device VPN. Some sites require manual in-app verification or only open in direct WebView mode without offline caching.

## FAQ

**I pasted a link and no images appeared?**
Check whether the site is region-blocked (try switching DoH, adding a proxy, or using a VPN), requires signing in (follow the in-app WebView login prompt), requires verification, or is a paid chapter. If it still fails, export sanitized diagnostics from Settings or open an [issue](https://github.com/DUXGVEB/RtMaga/issues).

**Why can some chapters not be cached offline?**
When standard extraction cannot retrieve image files cleanly, RtMaga falls back to opening the chapter directly in WebView so you can still read it, without saving pages to disk.

**Is iOS or desktop supported?**
No. RtMaga targets Android (`arm64-v8a`) only.

**Where is my data stored?**
Locally on your device in SQLite. There are no servers or cloud accounts. Use `.rtmaga` backups or encrypted Wi-Fi Sync to transfer your library to another phone.

## Building from Source

<details>
<summary>Expand build and development commands</summary>

**Prerequisites:** Rust 1.92+ (target `aarch64-linux-android`), Node.js 20+, Android Studio with JDK 21, Android SDK (`compileSdk 37`, `build-tools;36.0.0`), and NDK `28.2.13676358`.

```powershell
rustup target add aarch64-linux-android
npm install
npm --prefix ui install
```

| Command | Purpose |
| --- | --- |
| `npm run ui:check` | Type-check Svelte + TypeScript |
| `npm run ui:build` | Build frontend (`ui/dist`) |
| `cargo test -p mangacore` | Run core extraction engine tests |
| `npm run android:dev` | Run live on Android |
| `npm run android:build` | Build signed ARM64 APK |

To debug in Android Studio, run `npm run android:dev` and open `src-tauri/gen/android/`. To build a debug APK:

```powershell
npx tauri android build --target aarch64 --debug --apk
```

On Windows hosts without a Vulkan shader toolchain, set `RTMAGA_ANDROID_VULKAN=OFF` before building.

See [ANDROID-SIGNING.md](ANDROID-SIGNING.md) for release signing setup and [docs/url-extraction-workflow.md](docs/url-extraction-workflow.md) for the chapter extraction pipeline.

</details>

## Support and License

- Questions and discussion: [GitHub Discussions](https://github.com/DUXGVEB/RtMaga/discussions)
- Bug reports and feature requests: [GitHub Issues](https://github.com/DUXGVEB/RtMaga/issues/new/choose)
- Security vulnerabilities: see [SECURITY.md](SECURITY.md)

`Copyright (c) 2025-2026 RtMaga (DUXGVEB).`

Licensed under **AGPL-3.0-only** with Section 7 additional terms in [NOTICE](NOTICE).

[LICENSE](LICENSE) · [NOTICE](NOTICE) · [SECURITY](SECURITY.md) · [CONTRIBUTING](CONTRIBUTING.md) · [CHANGELOG](CHANGELOG.md)
