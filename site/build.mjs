import { copyFileSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const outDir = path.join(repoRoot, "_site");
const assetsDir = path.join(outDir, "assets");
const baseUrl = (process.env.SITE_BASE_URL || "https://github.com/DUXGVEB/RtMaga").replace(/\/+$/, "");

rmSync(outDir, { recursive: true, force: true });
mkdirSync(assetsDir, { recursive: true });

copyFileSync(path.join(__dirname, "styles.css"), path.join(outDir, "styles.css"));
copyFileSync(path.join(__dirname, "app.js"), path.join(outDir, "app.js"));
copyFileSync(path.join(repoRoot, "docs", "assets", "banner.svg"), path.join(assetsDir, "banner.svg"));
copyFileSync(path.join(repoRoot, "src-tauri", "icons", "128x128.png"), path.join(assetsDir, "icon.png"));

const ogImagePath = process.env.OG_IMAGE_FILE || "banner.png";

const indexHtml = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <meta name="google-site-verification" content="Qyxr1hYVJYUgVcZSjcY7__vz2I5Beqb8dc3ec0D8F8M">
  <meta name="msvalidate.01" content="0800EC2FC4A24BDD32E1C8C41C9D0100">
  <meta name="color-scheme" content="light dark">
  <script>try{document.querySelector('meta[name="color-scheme"]').content=localStorage.getItem("color-scheme")??"light dark";}catch{}</script>
  <title>RtMaga — Offline-First Android Manga Reader &amp; On-Device AI Translator</title>
  <meta name="description" content="Lightweight, open-source (AGPL-3.0) Android manga and comic reader. Paste a link to read, translate pages offline on-device with NMT Fast, Qwen3-0.6B, or Hy-MT3-1.8B, sync over encrypted Wi-Fi, zero tracking.">
  <meta name="keywords" content="RtMaga, Android manga reader, offline AI manga translator, open source manga reader, CBZ CBR PDF EPUB reader Android, Rust Tauri 2 Android, Obtainium, AGPL-3.0">
  <link rel="canonical" href="${baseUrl}/">
  <link rel="icon" type="image/png" href="assets/icon.png">
  <meta property="og:type" content="website">
  <meta property="og:title" content="RtMaga — Offline-First Android Manga Reader">
  <meta property="og:description" content="36.5 MB open-source Android manga reader with built-in offline AI page translation, paste-link extraction, DoH/proxy privacy, and encrypted local Wi-Fi Sync.">
  <meta property="og:url" content="${baseUrl}/">
  <meta property="og:image" content="${baseUrl}/assets/${ogImagePath}">
  <meta property="og:image:width" content="1280">
  <meta property="og:image:height" content="640">
  <meta property="og:image:alt" content="RtMaga offline-first Android manga reader banner">
  <meta name="twitter:card" content="summary_large_image">
  <meta name="twitter:title" content="RtMaga — Offline-First Android Manga Reader">
  <meta name="twitter:description" content="Lightweight 36.5 MB open-source Android manga reader with on-device offline AI page translation and zero tracking.">
  <meta name="twitter:image" content="${baseUrl}/assets/${ogImagePath}">
  <link rel="stylesheet" href="styles.css">
  <script type="application/ld+json">
  {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    "name": "RtMaga",
    "operatingSystem": "Android 7.0+ (ARM64)",
    "applicationCategory": "BooksAndReferenceApplication",
    "softwareVersion": "1.1.0",
    "license": "https://spdx.org/licenses/AGPL-3.0-only.html",
    "description": "Lightweight, offline-first, serverless Android manga and comic reader with built-in on-device AI page translation, DoH/proxy privacy, local archive support, and encrypted Wi-Fi Sync.",
    "url": "${baseUrl}/",
    "downloadUrl": "https://github.com/DUXGVEB/RtMaga/releases/latest",
    "codeRepository": "https://github.com/DUXGVEB/RtMaga",
    "offers": {
      "@type": "Offer",
      "price": "0",
      "priceCurrency": "USD"
    }
  }
  </script>
</head>
<body>
  <a href="#main-heading" class="skip-link visually-hidden">Skip to main content</a>

  <header class="site-header">
    <div class="container header-inner">
      <a href="#top" class="brand" aria-label="RtMaga home">
        <img src="assets/icon.png" alt="" width="32" height="32" class="brand-icon">
        <span class="brand-name">RtMaga</span>
      </a>
      <nav aria-label="Primary" class="primary-nav">
        <ul>
          <li><a href="#features">Features</a></li>
          <li><a href="#benchmarks">Benchmarks</a></li>
          <li><a href="#install">Install</a></li>
          <li><a href="#faq">FAQ</a></li>
          <li><a href="https://github.com/DUXGVEB/RtMaga">GitHub</a></li>
        </ul>
      </nav>
      <button type="button" id="theme-toggle" class="theme-toggle" aria-label="Toggle color theme">
        <span class="theme-label-dark">Dark</span>
        <span class="theme-label-light">Light</span>
      </button>
    </div>
  </header>

  <main id="top">
    <section class="hero">
      <div class="container hero-grid">
        <div class="hero-copy">
          <p class="eyebrow">Android 7.0+ ARM64 · AGPL-3.0-only · Zero Tracking</p>
          <h1 id="main-heading" tabindex="-1">Read manga on Android. Fast, offline-first, and yours.</h1>
          <p class="lead">
            Paste a link or import local comics. Translate raw pages offline right on your phone with on-device AI. No accounts, no servers, no ads, and no binary extension APKs.
          </p>
          <div class="cta-row">
            <a id="download-apk-btn" href="https://github.com/DUXGVEB/RtMaga/releases/latest" class="btn btn-primary">
              Download APK (<span id="release-version">v1.1.0</span>)
            </a>
            <a href="#install" class="btn btn-secondary">Track via Obtainium</a>
            <a href="https://github.com/DUXGVEB/RtMaga" class="btn btn-ghost">View Source</a>
          </div>
          <p id="release-meta" class="release-meta" aria-live="polite">
            Signed ARM64 APK · 36.5 MB · No AI weights bundled
          </p>
        </div>
        <figure class="hero-media">
          <img
            src="assets/banner.svg"
            alt="RtMaga offline-first Android manga reader interface preview with on-device AI translation"
            width="1280"
            height="640"
            fetchpriority="high"
            class="hero-banner"
          >
        </figure>
      </div>
    </section>

    <section class="metrics-strip">
      <div class="container">
        <dl class="metrics-grid">
          <div class="metric-card">
            <dt>APK Size</dt>
            <dd>36.5 MB</dd>
          </div>
          <div class="metric-card">
            <dt>Cold Startup</dt>
            <dd>~0.3 s</dd>
          </div>
          <div class="metric-card">
            <dt>Offline AI Speed</dt>
            <dd>~0.8 s / page</dd>
          </div>
          <div class="metric-card">
            <dt>Built-in Languages</dt>
            <dd>7 Locales</dd>
          </div>
        </dl>
      </div>
    </section>

    <section id="features" class="section">
      <div class="container">
        <h2>Built for modern Android manga reading</h2>
        <p class="section-intro">Powered by Rust, Tauri 2 Mobile, Svelte 5, Kotlin, and SQLite WAL for native mobile responsiveness without cloud lock-in.</p>
        <ul class="feature-grid">
          <li class="card">
            <h3>Paste a link and read</h3>
            <p>Paste any series, chapter, or catalog URL—or share straight from your browser. A 5-layer extraction cascade loads pages progressively without bundled third-party sources.</p>
          </li>
          <li class="card">
            <h3>On-device offline AI translation</h3>
            <p>Translate pages directly inside the reader with on-demand offline models (NMT Fast, Qwen3-0.6B, Hy-MT3-1.8B), online providers, local servers, or your own external AI API.</p>
          </li>
          <li class="card">
            <h3>No binary extension APKs</h3>
            <p>Save website sources or extract external URLs from public extension index formats (<code>index.pb</code>, <code>index.min.json</code>, <code>repo.json</code>) without running untrusted <code>.apk</code> or <code>.wasm</code> code.</p>
          </li>
          <li class="card">
            <h3>Offline comics &amp; encrypted Wi-Fi Sync</h3>
            <p>Import local <code>.cbz</code>, <code>.cbr</code>, <code>.cb7</code>, <code>.cbt</code>, <code>.epub</code>, <code>.pdf</code>, and image folders. Export <code>.rtmaga</code> backups or pair two phones over encrypted LAN via QR or PIN.</p>
          </li>
          <li class="card">
            <h3>Privacy &amp; censorship resilience</h3>
            <p>Zero accounts and zero telemetry. Built-in DNS-over-HTTPS, global or per-domain fail-closed proxy (<code>HTTP</code>, <code>HTTPS</code>, <code>socks5h://</code>), SSRF filtering, and redacted diagnostics.</p>
          </li>
          <li class="card">
            <h3>Monochrome glass &amp; Flex Cards</h3>
            <p>System/Light/Dark glass UI, custom image or video backgrounds, edge tap &amp; auto-scroll Webtoon controls, one-handed mode, and shareable Manga Flex Cards with QR codes.</p>
          </li>
        </ul>

        <div class="locale-bar">
          <p class="locale-title">Localized in 7 languages out of the box:</p>
          <ul class="locale-list">
            <li>English</li>
            <li lang="vi">Tiếng Việt</li>
            <li lang="zh">中文</li>
            <li lang="ja">日本語</li>
            <li lang="ru">Русский</li>
            <li lang="ko">한국어</li>
            <li lang="th">ไทย</li>
          </ul>
        </div>
      </div>
    </section>

    <section id="benchmarks" class="section section-alt">
      <div class="container">
        <h2>Measured on-device benchmarks</h2>
        <p class="section-intro">Tested on Redmi Turbo 3 (Snapdragon 8s Gen 3, 12 GB RAM) with a 20-page sample chapter (10 speech bubbles per page). Battery temperature increased only +3.5 °C.</p>
        <div class="table-wrap" tabindex="0" role="region" aria-label="On-device offline AI translation benchmarks">
          <table>
            <caption>Offline AI translation performance and memory footprint</caption>
            <thead>
              <tr>
                <th scope="col">Model</th>
                <th scope="col">Optional Download</th>
                <th scope="col">First Page</th>
                <th scope="col">Next Pages</th>
                <th scope="col">Peak RAM</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <th scope="row">Reading only</th>
                <td>0 MB (bundled 36.5 MB)</td>
                <td>~2.0 s / 20 pages</td>
                <td>Progressive</td>
                <td>~190–220 MB</td>
              </tr>
              <tr>
                <th scope="row">NMT Fast</th>
                <td>0.33 GB</td>
                <td>~0.9 s</td>
                <td>~0.8 s</td>
                <td>~470 MB</td>
              </tr>
              <tr>
                <th scope="row">Qwen3-0.6B</th>
                <td>0.34 GB</td>
                <td>~6.4 s</td>
                <td>~1.7 s (with NMT Fast)</td>
                <td>~1.2 GB</td>
              </tr>
              <tr>
                <th scope="row">Hy-MT3-1.8B</th>
                <td>1.83 GB</td>
                <td>~11 s (with NMT Fast)</td>
                <td>~2.3 s (with NMT Fast)</td>
                <td>~2.6 GB (freed after 90 s)</td>
              </tr>
            </tbody>
          </table>
        </div>
      </div>
    </section>

    <section id="install" class="section">
      <div class="container install-grid">
        <div class="card">
          <h2>Direct APK Install</h2>
          <ol class="steps-list">
            <li>Download the latest signed <code>arm64-v8a</code> APK from <a href="https://github.com/DUXGVEB/RtMaga/releases/latest">GitHub Releases</a>.</li>
            <li>Install on Android 7.0+ (allow installing unknown apps from your browser or file manager).</li>
            <li>Check for updates anytime inside <strong>Settings → System</strong>.</li>
          </ol>
        </div>
        <div class="card">
          <h2>Auto-Update with Obtainium</h2>
          <ol class="steps-list">
            <li>Install <a href="https://github.com/ImranR98/Obtainium">Obtainium</a> on your Android device.</li>
            <li>Tap <strong>Add App</strong> and paste the official RtMaga GitHub repository URL below.</li>
            <li>Obtainium tracks signed ARM64 releases straight from GitHub without third-party stores.</li>
          </ol>
          <div class="copy-box">
            <code id="repo-url-code">https://github.com/DUXGVEB/RtMaga</code>
            <button type="button" id="copy-repo-btn" class="btn btn-secondary btn-sm">Copy URL</button>
            <a id="obtainium-link" href="https://github.com/DUXGVEB/RtMaga" class="btn btn-primary btn-sm">Open in Obtainium</a>
          </div>
          <p id="copy-status" class="status-msg" aria-live="polite"></p>
        </div>
      </div>
    </section>

    <section id="faq" class="section section-alt">
      <div class="container">
        <h2>Frequently asked questions</h2>
        <div class="faq-list">
          <details name="faq">
            <summary>Does RtMaga bundle manga websites or bypass paywalls?</summary>
            <p>No. RtMaga does not bundle third-party sources or bypass unpurchased paid/VIP chapters, DRM, or geo-blocks. You bring your own links or local comic archives.</p>
          </details>
          <details name="faq">
            <summary>Is RtMaga completely open source?</summary>
            <p>Yes. RtMaga is licensed under AGPL-3.0-only with Section 7 attribution and trademark terms in NOTICE. Optional Google ML Kit OCR/translation modules are downloaded only on demand and are never bundled into the APK.</p>
          </details>
          <details name="faq">
            <summary>Where is my reading library stored?</summary>
            <p>Entirely on your Android device in local SQLite storage. There are no servers, accounts, or cloud tracking. Move libraries between phones with <code>.rtmaga</code> backups or encrypted local Wi-Fi Sync.</p>
          </details>
          <details name="faq">
            <summary>Does RtMaga support iOS or desktop operating systems?</summary>
            <p>No. RtMaga is focused exclusively on Android (<code>arm64-v8a</code>, Android 7.0+).</p>
          </details>
        </div>
      </div>
    </section>
  </main>

  <footer class="site-footer">
    <div class="container footer-inner">
      <p>Copyright &copy; 2025–2026 RtMaga (DUXGVEB) · Licensed under AGPL-3.0-only.</p>
      <nav aria-label="Footer">
        <ul class="footer-links">
          <li><a href="https://github.com/DUXGVEB/RtMaga">Repository</a></li>
          <li><a href="https://github.com/DUXGVEB/RtMaga/releases">Releases</a></li>
          <li><a href="https://github.com/DUXGVEB/RtMaga/discussions">Discussions</a></li>
          <li><a href="https://github.com/DUXGVEB/RtMaga/issues">Issues</a></li>
        </ul>
      </nav>
    </div>
  </footer>

  <script src="app.js" defer></script>
</body>
</html>
`;

const robotsTxt = `User-agent: *\nAllow: /\nSitemap: ${baseUrl}/sitemap.xml\n`;

const sitemapXml = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="https://www.sitemaps.org/schemas/sitemap/0.9">\n  <url>\n    <loc>${baseUrl}/</loc>\n    <changefreq>weekly</changefreq>\n    <priority>1.0</priority>\n  </url>\n</urlset>\n`;

const obtainiumConfig = {
  id: "com.rtmaga.reader",
  url: "https://github.com/DUXGVEB/RtMaga",
  author: "DUXGVEB",
  name: "RtMaga",
  preferredApkIndex: 0,
  additionalSettings: JSON.stringify({
    includePrereleases: false,
    fallbackToOlderReleases: true,
    versionDetection: true,
    apkFilterRegEx: "arm64\\.apk$",
    autoApkFilterByArch: true,
    appName: "RtMaga",
    about: "Offline-first Android manga reader with built-in on-device AI page translation.",
  }),
};

writeFileSync(path.join(outDir, "index.html"), indexHtml, "utf8");
writeFileSync(path.join(outDir, "robots.txt"), robotsTxt, "utf8");
writeFileSync(path.join(outDir, "sitemap.xml"), sitemapXml, "utf8");
writeFileSync(path.join(outDir, "obtainium-config.json"), `${JSON.stringify(obtainiumConfig, null, 2)}\n`, "utf8");
