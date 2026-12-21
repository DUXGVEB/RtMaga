# RtMaga

**Read manga on Android — lightweight, fast.** No servers, no accounts, no tracking.

[*Android* **7.0+**](#-quick-start) · [*CPU* **ARM64**](#-quick-start) · [*Offline* **first**](#-offline-comics) · [*Languages* **7**](#-personalization) · [*No* **account**](#-privacy--networking)

[**⬇️ Download APK**](https://github.com/DUXGVEB/RtMaga/releases) · [🚀 Quick Start](#-quick-start) · [📖 User Guide](#-user-guide) · [❓ FAQ](#-faq) · [🔧 For Developers](#-for-developers)

> [!WARNING]
> This is a **beta release**. The app is still under active development and may contain bugs or unexpected changes.

## ✨ What Makes It Different

|  |  |
| --- | --- |
| 🔗 **Paste a link and read** | Paste any public series, chapter, or catalog URL, or share links from another app — RtMaga finds the page images automatically. |
| 🌐 **Multiple sources & extensions** | Save sources, browse catalogs, search across sources at once, and install extensions. |
| 💾 **Backup & sync** | Export `.rtmaga` backups and sync over encrypted Wi-Fi. |
| 🎨 **Make it yours** | Light/dark themes, custom image or video backgrounds, 7 languages, and one-handed mode. |
| 🔒 **Private by default** | DNS-over-HTTPS, proxy support, no accounts, and zero telemetry. |

## 🚀 Quick Start

1. **Download the latest `.apk`** from [Releases](https://github.com/DUXGVEB/RtMaga/releases).
2. **Install it** — if Android prompts you, allow installing unknown apps from your browser or file manager.
3. **Open RtMaga**, paste a public manga link, and start reading.

## 📖 User Guide

### 🔗 Adding Manga

1. **Paste a link** to a series, chapter, or catalog page into RtMaga.
2. **Share from another app** — from any browser or app, tap *Share* and choose RtMaga.

The app detects the page, extracts images, and lets you read right away. Pages load progressively as you scroll.

### 🌐 Sources & Catalogs

- Save and organize your favorite **sources**.
- Browse **catalogs** with web filters and tag filtering.
- **Search multiple sources** at once with streaming results.

### 🧩 Extensions

Add extension repositories or import packages from a URL or local file.

### 📱 Reading

| Mode & Controls | Best For |
| --- | --- |
| **Vertical / Webtoon** | Continuous vertical scroll with auto Webtoon detection, adjustable page gaps, margins, and no-gap mode |
| **Edge Tap & Hold** | Tap the left/right 1/3 edge for smooth page turns, hold to auto-scroll continuously, plus hands-free auto-scroll with adjustable speed |
| **Page Tools** | Double-tap or pinch to zoom, long-press the center area to save an image or set it as the manga cover, and auto-append the next chapter |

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

## ⚠️ Important Limitations

> [!IMPORTANT]
> RtMaga only reads **public pages**. Login-required chapters, paid/VIP chapters, verification walls, and DRM-protected images are treated as access gates and **will not be bypassed**. Some sites require manual in-app verification or only open in direct WebView mode without offline caching.

## ❓ FAQ

**I pasted a link and no images appeared?**

Check whether the chapter requires login, payment, or verification. If it is a public page and still fails, try again later, submit a bug report in the app, or open an [issue](https://github.com/DUXGVEB/RtMaga/issues) with the page link.

**Why can some chapters not be read offline?**

When standard extraction cannot retrieve images, the app opens the chapter directly in WebView so you can still read it, without saving images offline.

**Does RtMaga support iPhone or desktop?**

Not currently. RtMaga is focused on completing the Android beta first.

**Where is my data stored?**

Entirely on your device. RtMaga has no servers or cloud storage. To move your library to another device, use `.rtmaga` backups or Wi-Fi Sync.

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

## 📄 License

`Copyright (c) 2025-2026 RtMaga (DUXGVEB). All rights reserved.`

RtMaga is **source-available** software — **not** OSI open source — governed by the **RtMaga Source-Available License v1.0**.

[LICENSE](LICENSE) · [COPYRIGHT](COPYRIGHT.md) · [NOTICE](NOTICE) · [CONTRIBUTING](CONTRIBUTING.md) · [THIRD-PARTY-LICENSES](THIRD-PARTY-LICENSES.md) · [CHANGELOG](CHANGELOG.md)

Made with ❤️ for manga readers.
