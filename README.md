<div align="center">

<img src="docs/assets/banner.svg" alt="RtMaga — Offline-First Android Manga Reader" width="100%" />

<br />
<br />

<a href="https://github.com/DUXGVEB/RtMaga/releases/latest"><img src="docs/assets/badge-android.svg" alt="Android 7.0+ ARM64" /></a>
<a href="LICENSE"><img src="docs/assets/badge-license.svg" alt="License AGPL-3.0-only" /></a>
<a href="#-benchmarks--system-requirements"><img src="docs/assets/badge-size.svg" alt="APK 36.5 MB" /></a>
<a href="#-in-app-translation"><img src="docs/assets/badge-ai.svg" alt="Offline AI Translate" /></a>
<a href="#-install-with-obtainium"><img src="docs/assets/badge-obtainium.svg" alt="Obtainium Ready" /></a>

<p><strong>Read manga on Android — lightweight, fast, and offline-first.</strong><br />No servers, no accounts, no ads, no tracking, and no binary extension APKs.</p>

<p>
  <a href="https://github.com/DUXGVEB/RtMaga/releases/latest"><strong>⬇️ Download Latest APK</strong></a> ·
  <a href="#-quick-start">🚀 Quick Start</a> ·
  <a href="#-install-with-obtainium">🔄 Obtainium</a> ·
  <a href="#-user-guide">📖 User Guide</a> ·
  <a href="#-benchmarks--system-requirements">📊 Benchmarks</a> ·
  <a href="#-faq">❓ FAQ</a> ·
  <a href="https://github.com/DUXGVEB/RtMaga/discussions">💬 Discussions</a>
</p>

</div>

## ✨ Why RtMaga

| Feature | What You Get |
| --- | --- |
| 🔗 **Paste a link and read** | Paste a series, chapter, or catalog URL — or share links from any browser — and RtMaga extracts page images automatically. |
| 🈯 **Built-in offline AI page translation** | Translate manga pages directly inside the reader with on-device models (`NMT Fast`, `Qwen3-0.6B`, `Hy-MT3-1.8B`), online providers, local servers, or custom AI APIs. |
| 🌐 **Sources without binary extension APKs** | Save website sources or parse public extension index URLs (`index.pb`, `index.min.json`, `index.json`, `repo.json`) to extract external URLs safely without downloading or running `.apk` or `.wasm` binaries. |
| 📂 **Offline comics & encrypted Wi-Fi Sync** | Read local `.cbz`, `.cbr`, `.cb7`, `.cbt`, `.epub`, `.pdf`, and image folders; export `.rtmaga` backups and sync devices over encrypted local Wi-Fi via QR or PIN. |
| 🔒 **Private and resilient by default** | Built-in DNS-over-HTTPS, global or per-domain fail-closed proxy (`HTTP` / `HTTPS` / `socks5h://`), SSRF protection, no accounts, and zero telemetry. |
| 🎨 **Customizable monochrome glass UI** | Light/dark/system themes, custom image or video backgrounds, Flex Share Cards, one-handed mode, and 7 built-in languages. |

## 🚀 Quick Start

1. **Download the latest `.apk`** (`arm64-v8a`) from [GitHub Releases](https://github.com/DUXGVEB/RtMaga/releases/latest).
2. **Install it** — if Android prompts you, allow installing unknown apps from your browser or file manager.
3. **Open RtMaga**, paste a manga link or import local comics, and start reading.

### 🔄 Install with Obtainium

Track automatic updates straight from GitHub Releases using [Obtainium](https://github.com/ImranR98/Obtainium):

1. Open **Obtainium** and tap **Add App**.
2. Paste `https://github.com/DUXGVEB/RtMaga` into the **App Source URL** field.
3. Tap **Add** — Obtainium detects the signed `arm64` APK from each GitHub Release automatically.

You can also check for and install GitHub updates directly inside RtMaga under **Settings → System**.

## 📖 User Guide

### 🔗 Adding Manga

1. **Paste a link** to a series, chapter, or catalog page into RtMaga.
2. **Share from another app** — from any browser or app, tap *Share* and choose RtMaga.

The app detects the page, extracts images, and lets you read right away. A pre-adapter URL guard blocks direct single-image or non-manga post links before fetching, while keeping title-to-URL suggestions working. Pages load progressively as you scroll.

### 🌐 Sources & Extension URLs

Paste a URL directly into the **Sources** URL bar — RtMaga automatically detects the link type before fetching:

- **Website source URL:** saves straight to your **Sources** list so you can browse catalogs with web/tag filters and search across multiple sources at once.
- **Extension index URLs from popular manga reader apps:** paste a public extension repository URL or index link (such as `index.pb`, `index.min.json`, `index.json`, `sources.json`, `versioning.json`, `repo.json`, or a repository page containing one) to extract external manga website URLs.
- **Filter & pick before saving:** search extracted sources by name or domain, filter by language and safety rating (`All`, `Safe`, `18+`), check which sources are already added, and import only the ones you choose.
- **Extension URL History:** pasted extension URLs are saved locally under **Extension URL History** on the **Sources** page so you can reopen cached lists offline, tap **Refresh** to fetch the latest URLs on demand, or delete entries anytime.

> [!NOTE]
> RtMaga only extracts external website URLs from public extension indexes. It does **not** download or execute binary extension packages (`.apk`, `.aix`, `.wasm`, `.zip`, etc.) and does not bundle any third-party source or extension URLs.

### 🔐 Website Login (WebView)

For manga or source URLs that require signing in:

1. When the app prompts that sign-in is required, tap **Continue**.
2. Sign in manually inside the HTTPS-only in-app WebView, then tap **Done**.
3. RtMaga retries loading once automatically with your session.

- **Privacy:** RtMaga never reads or stores passwords, does not inject scripts into login forms, and excludes session cookies/tokens from logs, bug reports, exports, QR codes, and backups.
- **Sign out:** Log out per domain or clear all sessions anytime in **Settings → Network → Web login sessions**.
- **Account risk:** Some websites prohibit automated tools; using your account may lead to restrictions or suspension.
- **Limits:** Websites that only allow Google sign-in may be blocked in embedded WebView (`disallowed_useragent`); use another sign-in method when available. Unpurchased paid/VIP chapters are never bypassed.

### 📱 Reading

| Mode & Controls | Best For |
| --- | --- |
| **Vertical / Webtoon** | Continuous vertical scroll with auto Webtoon detection, adjustable page gaps, margins, and no-gap mode |
| **Edge Tap & Hold** | Tap the left/right 1/3 edge for smooth page turns, hold to auto-scroll continuously, plus hands-free auto-scroll with adjustable speed |
| **Page Tools** | Double-tap or pinch to zoom, long-press the center area to save an image or set it as the manga cover, and auto-append the next chapter |

### 🈯 In-App Translation

RtMaga includes built-in manga page translation directly inside the reader across multiple source and target languages, supporting standard online translation, optional on-device offline packages, local translation servers, and custom external AI APIs. Optional on-demand Google ML Kit OCR/translation modules are downloaded only when selected by the user and are never bundled into the APK.

### 📚 Library & Updates

- Views: **Home**, **Sources**, **Bookmarks**, **History**, **Search**, **Notifications** drawer, and **Hidden Manga** management.
- **New chapter checks** run automatically on your schedule or manually, with notifications.
- 🎲 **Random manga** picker from your library or bookmarks with genre filtering.
- 🔔 **Reading progress notification**: resume or dismiss directly from the notification shade, with privacy mode. Interrupted sessions are recovered automatically.

### 📂 Offline Comics

Import local comics from your device and read completely offline:

`.cbz` / `.zip` · `.cbr` / `.rar` · `.cb7` / `.7z` · `.cbt` / `.tar` · `.epub` · `.pdf` · local image folders

### 💾 Backup & Restore

| Action | How |
| --- | --- |
| **Backup** library | Export a `.rtmaga` file via Android storage |
| **Restore** | Import a `.rtmaga` file — preview, pick sections, then **Smart Merge** or **Overwrite** |

### 📶 Wi-Fi Sync

Sync your library between two devices on the same network without an account. Pair via **QR code** or **PIN**; all transferred data is **encrypted**.

### 🖼️ Sharing

- Share manga links as a **QR code**.
- Create a **Manga Flex Card**: pick light/dark theme, toggle cover, info, tags, stats, QR, and progress — then share or save to your gallery.

### 🎨 Personalization

- Monochrome glass UI: **System**, **Light**, **Dark**
- Reorder bottom navigation tabs
- Custom **image or video backgrounds** with crop, per-theme blur, and video mute
- **One-handed mode** and **Reduce Motion**
- 🌏 **7 languages:** English · Tiếng Việt · 中文 · 日本語 · Русский · 한국어 · ไทย

### 🔒 Privacy & Networking

- 🚫 **No accounts, no cloud, no telemetry**
- 🌐 **DNS-over-HTTPS**: built-in providers or custom profiles with latency checks and Android Private DNS status
- 🧭 **Proxy** (`HTTP` / `HTTPS` / `socks5h://`) globally or per domain with speed limits. If a proxy fails, RtMaga **fails closed** instead of leaking your real connection
- 🛡️ Blocks unsafe local/private network addresses (SSRF protection)
- 🧹 **Bounded cache** with per-source and per-manga inspection/clearing; temporary chapter pages are cleaned on exit

### 🧰 System Tools

- View and export **diagnostic logs** (sensitive data redacted)
- Build **bug reports** and feedback
- **Check for updates** on GitHub and install APKs inside the app

## 📊 Benchmarks & System Requirements

Tested on a **Redmi Turbo 3** (Snapdragon 8s Gen 3, 12 GB RAM) with a 20-page sample chapter (10 speech bubbles per page).

### ⚡ Speed

| Action | Result |
| --- | --- |
| **App size** | `36.5 MB` *(no AI models bundled)* |
| **App startup** | `~0.3 s` |
| **Open a manga link** | `~2.3 s` |
| **Load a 20-page chapter** | `~2.0 s` *(standard)* · `~2.5–2.9 s` *(dynamic sites)* |

### 🈯 Offline AI Translation Speed

| Model | Download | First Page | Next Pages |
| --- | --- | --- | --- |
| **NMT Fast** | `0.33 GB` | `~0.9 s` | `~0.8 s` |
| **Qwen3-0.6B** | `0.34 GB` | `~6.4 s` | `~1.7 s` *(with NMT Fast)* · `~3 s` *(alone)* |
| **Hy-MT3-1.8B** | `1.83 GB` | `~11 s` *(with NMT Fast)* · `~19 s` *(alone)* | `~2.3 s` *(with NMT Fast)* · `~10.6 s` *(alone)* |

> [!TIP]
> Keep **NMT Fast** installed together with **Qwen3-0.6B** or **Hy-MT3-1.8B** for much faster page translation. Battery temperature rose only `+3.5 °C` (`29 °C → 32.5 °C`) across testing.

### 🧠 Memory (RAM) Used

| Usage | RAM Used |
| --- | --- |
| **Browsing library** | `~190 MB` |
| **Reading a chapter** | `~220 MB` *(up to `~320 MB` in WebView)* |
| **Translating — NMT Fast** | `~470 MB` |
| **Translating — Qwen3-0.6B** | `~1.2 GB` |
| **Translating — Hy-MT3-1.8B** | `~2.6 GB` *(auto-freed after 90 s idle)* |

### 📱 Recommended Phone Specs

| Usage / Model | Minimum | Best Experience |
| --- | --- | --- |
| **Reading only** | Android 7.0+, **3 GB RAM**, **300 MB** free | Android 11+, **6 GB+ RAM**, **1–2 GB** free |
| **NMT Fast** *(fastest)* | **3 GB RAM**, **0.5 GB** free | **4 GB+ RAM** |
| **Qwen3-0.6B** *(balanced)* | **4 GB RAM**, **1 GB** free | **6–8 GB RAM**, mid-range or flagship chip |
| **Hy-MT3-1.8B** *(best quality)* | **6 GB RAM**, **3.2 GB** free | **8–12 GB RAM**, flagship chip *(e.g. Snapdragon 8s Gen 3 / 8 Gen 2+)* |

## ⚠️ Important Limitations

> [!IMPORTANT]
> Unpurchased paid/VIP chapters, geo-blocked/region-restricted manga, verification walls, and DRM-protected images are treated as access gates and **will not be bypassed**. If a site is region-restricted, try switching the built-in **DNS-over-HTTPS** provider or configuring a **Proxy** in **Settings → Network** (or using a VPN on your device); if it still fails, check whether the website requires signing in before reporting an issue. Login-required sites are supported via manual sign-in in the in-app HTTPS WebView, though sites prohibiting automated tools may restrict accounts and Google-only sign-in may be blocked (`disallowed_useragent`). Some sites require manual in-app verification or only open in direct WebView mode without offline caching.

## ❓ FAQ

**I pasted a link and no images appeared?**

RtMaga does not support bypassing geo-blocked/region-restricted manga. If a site is blocked in your region, try switching the built-in **DNS-over-HTTPS** provider or configuring a **Proxy** in **Settings → Network** (or a VPN on your device). If it still fails, check whether the site requires signing in (follow the in-app WebView login prompt), verification, or purchasing a paid chapter before submitting a bug report in the app or opening an [issue](https://github.com/DUXGVEB/RtMaga/issues) with sanitized diagnostic details.

**Why can some chapters not be read offline?**

When standard extraction cannot retrieve images, the app opens the chapter directly in WebView so you can still read it, without saving images offline.

**Does RtMaga support iPhone or desktop?**

Not currently. RtMaga is focused exclusively on Android (`arm64-v8a`).

**Where is my data stored?**

Entirely on your device. RtMaga has no servers or cloud storage. To move your library to another device, use `.rtmaga` backups or encrypted Wi-Fi Sync.

## 🔧 For Developers

<details>
<summary><strong>Expand to view build &amp; dev commands</strong></summary>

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

To debug in Android Studio: run `npm run android:dev`, then open `src-tauri/gen/android/`. You can build a debug APK with:

```powershell
npx tauri android build --target aarch64 --debug --apk
```

> On Windows hosts without a Vulkan shader toolchain, set `RTMAGA_ANDROID_VULKAN=OFF` before building.

See [ANDROID-SIGNING.md](ANDROID-SIGNING.md) for release signing setup and [docs/url-extraction-workflow.md](docs/url-extraction-workflow.md) for the chapter extraction pipeline.

**Stack:** *Rust* · *Tauri 2* · *Svelte 5* · *Kotlin* · *SQLite*

</details>

## 🤝 Community & Support

- **Questions & ideas:** Start a thread in [GitHub Discussions](https://github.com/DUXGVEB/RtMaga/discussions).
- **Bug reports & feature requests:** Open a structured [GitHub Issue](https://github.com/DUXGVEB/RtMaga/issues/new/choose).
- **Security disclosures:** Review [SECURITY.md](SECURITY.md) before reporting vulnerabilities.
- **Star this repository** if RtMaga improves your Android reading workflow.

## 📄 License

`Copyright (c) 2025-2026 RtMaga (DUXGVEB).`

RtMaga is licensed under **AGPL-3.0-only** (GNU Affero General Public License v3.0 only) with Section 7 additional terms in [NOTICE](NOTICE).

[LICENSE](LICENSE) · [NOTICE](NOTICE) · [SECURITY](SECURITY.md) · [CONTRIBUTING](CONTRIBUTING.md) · [CHANGELOG](CHANGELOG.md)

Made with ❤️ for manga readers.
