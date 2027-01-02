const REPO_API_LATEST = "https://api.github.com/repos/DUXGVEB/RtMaga/releases/latest";
const REPO_URL = "https://github.com/DUXGVEB/RtMaga";

function getSystemScheme() {
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function getStoredScheme() {
  try {
    const value = localStorage.getItem("color-scheme");
    return value === "light" || value === "dark" ? value : null;
  } catch {
    return null;
  }
}

function applyScheme(value) {
  const meta = document.querySelector('meta[name="color-scheme"]');
  if (meta) {
    meta.content = value ?? "light dark";
  }
}

function initThemeToggle() {
  const button = document.getElementById("theme-toggle");
  if (!button) return;

  button.addEventListener("click", () => {
    const current = getStoredScheme() ?? getSystemScheme();
    const target = current === "dark" ? "light" : "dark";
    const system = getSystemScheme();
    try {
      if (target === system) {
        localStorage.removeItem("color-scheme");
        applyScheme(null);
      } else {
        localStorage.setItem("color-scheme", target);
        applyScheme(target);
      }
    } catch {
      applyScheme(target === system ? null : target);
    }
  });

  window.addEventListener("storage", (event) => {
    if (event.key === "color-scheme") {
      applyScheme(getStoredScheme());
    }
  });
}

function initCopyObtainiumUrl() {
  const button = document.getElementById("copy-repo-btn");
  const status = document.getElementById("copy-status");
  if (!button || !status) return;

  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(REPO_URL);
      status.textContent = "Copied repository URL. Paste it into Obtainium -> Add App.";
    } catch {
      status.textContent = `Copy manually: ${REPO_URL}`;
    }
  });
}

async function hydrateLatestRelease() {
  const button = document.getElementById("download-apk-btn");
  const versionSpan = document.getElementById("release-version");
  const metaLine = document.getElementById("release-meta");
  if (!button || !versionSpan || !metaLine) return;

  try {
    const response = await fetch(REPO_API_LATEST, {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!response.ok) return;
    const release = await response.json();
    const tag = typeof release.tag_name === "string" ? release.tag_name : "";
    const assets = Array.isArray(release.assets) ? release.assets : [];
    const apk = assets.find(
      (item) => typeof item.name === "string" && item.name.toLowerCase().endsWith(".apk")
    );
    if (tag) {
      versionSpan.textContent = tag;
    }
    if (apk && typeof apk.browser_download_url === "string") {
      button.href = apk.browser_download_url;
      const sizeMb = typeof apk.size === "number" ? (apk.size / (1024 * 1024)).toFixed(1) : "36.5";
      metaLine.textContent = `Signed ARM64 APK · ${sizeMb} MB · ${apk.name}`;
    }
  } catch {
    return;
  }
}

function initObtainiumLink() {
  const link = document.getElementById("obtainium-link");
  if (!link) return;
  const payload = JSON.stringify({
    id: "com.rtmaga.reader",
    url: REPO_URL,
    author: "DUXGVEB",
    name: "RtMaga",
  });
  link.href = `obtainium://app/${encodeURIComponent(payload)}`;
}

initThemeToggle();
initCopyObtainiumUrl();
initObtainiumLink();
hydrateLatestRelease();
