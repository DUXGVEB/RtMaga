<script lang="ts">
  import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
  import {
    AlertTriangle,
    ArrowLeft,
    BookOpen,
    Check,
    ChevronDown,
    Clock,
    Download,
    FileUp,
    FolderGit2,
    Globe,
    Link2,
    Lock,
    Package,
    Plus,
    RefreshCw,
    Search,
    Trash2,
    X,
  } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatExtensionError } from "../api";
  import {
    adaptiveOverlay,
    backdropFade,
    collapseReveal,
    createOverlayGuard,
    popoverPop,
    pressable,
  } from "../motion";
  import { deviceEnv } from "../stores/deviceEnv.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type {
    ExtensionCatalogItem,
    ExtensionCatalogPage,
    ExtensionChapterEntry,
    ExtensionMangaDetails,
    ExtensionRepoEntryView,
    ExtensionRepoView,
    FormattedAppError,
    InstalledExtensionView,
  } from "../types";
  import LatticeLoader from "./LatticeLoader.svelte";
  import SquishSwitch from "./SquishSwitch.svelte";

  type ImportMode = "repo" | "url" | "file";
  type PanelTab = "repos" | "extensions";

  let repos = $state<ExtensionRepoView[]>([]);
  let extensions = $state<InstalledExtensionView[]>([]);
  let loading = $state(false);
  let expanded = $state(false);
  let activeTab = $state<PanelTab>("extensions");
  let platform = $state<"windows" | "android" | "other">("windows");

  let importModalOpen = $state(false);
  let importMode = $state<ImportMode>("repo");
  let repoUrlInput = $state("");
  let repoNameInput = $state("");
  let directUrlInput = $state("");
  let submitting = $state(false);
  let dragOver = $state(false);
  let modalError = $state<FormattedAppError | null>(null);
  let panelError = $state<FormattedAppError | null>(null);

  let refreshingRepoId = $state<number | null>(null);
  let expandedRepoId = $state<number | null>(null);
  let installingEntryKey = $state<string | null>(null);
  let confirmDeleteRepoId = $state<number | null>(null);
  let confirmDeleteExtId = $state<number | null>(null);
  let togglingExtId = $state<number | null>(null);

  let activeBrowseExtId = $state<number | null>(null);
  let browseQuery = $state("");
  let browsePage = $state(1);
  let browseLoading = $state(false);
  let browseError = $state<FormattedAppError | null>(null);
  let browseCatalog = $state<ExtensionCatalogPage | null>(null);
  let selectedDetails = $state<ExtensionMangaDetails | null>(null);
  let selectedChapters = $state<ExtensionChapterEntry[]>([]);
  let detailsLoading = $state(false);

  let fileInputEl = $state<HTMLInputElement | null>(null);
  const modalGuard = createOverlayGuard(180);
  const t = $derived(settingsStore.t);

  async function refreshAll(autoExpandIfPopulated = false) {
    loading = true;
    try {
      const [loadedRepos, loadedExts] = await Promise.all([
        api.listExtensionRepos(),
        api.listInstalledExtensions(),
      ]);
      repos = loadedRepos;
      extensions = loadedExts;
      if (autoExpandIfPopulated && (loadedRepos.length > 0 || loadedExts.length > 0)) {
        expanded = true;
        activeTab = loadedExts.length > 0 ? "extensions" : "repos";
      }
    } catch (err) {
      panelError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    let disposed = false;
    void api
      .getPlatform()
      .then((p) => {
        if (!disposed) platform = p;
      })
      .catch(() => {});

    void refreshAll(true);

    const unregisterBack = router.registerBackInterceptor(() => {
      if (importModalOpen && !submitting) {
        importModalOpen = false;
        return true;
      }
      return false;
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && importModalOpen && !submitting) {
        importModalOpen = false;
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      disposed = true;
      unregisterBack();
      window.removeEventListener("keydown", onKeyDown);
    };
  });

  function openImportModal(mode: ImportMode) {
    if (!modalGuard.canAct()) return;
    modalGuard.lock();
    importMode = mode;
    modalError = null;
    dragOver = false;
    importModalOpen = true;
  }

  function closeImportModal() {
    if (submitting) return;
    if (!modalGuard.canAct()) return;
    modalGuard.lock();
    importModalOpen = false;
    modalError = null;
    dragOver = false;
  }

  async function submitRepoImport() {
    const url = repoUrlInput.trim();
    if (!url || submitting) return;
    submitting = true;
    modalError = null;
    panelError = null;
    try {
      const added = await api.addExtensionRepo(url, repoNameInput.trim() || null);
      repoUrlInput = "";
      repoNameInput = "";
      importModalOpen = false;
      expanded = true;
      activeTab = "repos";
      await refreshAll();
      expandedRepoId = added.id;
      toasts.push(t.extRepoAddedToast(added.name), "success", 3200);
    } catch (err) {
      modalError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      submitting = false;
    }
  }

  async function submitDirectUrlImport() {
    const url = directUrlInput.trim();
    if (!url || submitting) return;
    submitting = true;
    modalError = null;
    panelError = null;
    try {
      const installed = await api.importExtensionFromUrl(url);
      directUrlInput = "";
      importModalOpen = false;
      expanded = true;
      activeTab = "extensions";
      await refreshAll();
      toasts.push(t.extInstalledToast(installed.name), "success", 3200);
    } catch (err) {
      modalError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      submitting = false;
    }
  }

  async function pickLocalPackage() {
    if (submitting) return;
    modalError = null;

    if (platform === "android") {
      fileInputEl?.click();
      return;
    }

    try {
      const selected = await openNativeDialog({
        multiple: false,
        directory: false,
        title: t.extChooseFileBtn,
        filters: [
          {
            name: t.extChooseFileBtn,
            extensions: [
              "json",
              "zip",
              "wasm",
              "aix",
              "js",
              "mjs",
              "cjs",
              "ts",
              "stt",
              "lua",
              "apk",
              "cs3",
              "dex",
            ],
          },
          {
            name: "*",
            extensions: ["*"],
          },
        ],
      });
      if (!selected) return;
      const chosenPath = Array.isArray(selected) ? selected[0] : selected;
      if (!chosenPath || typeof chosenPath !== "string") return;

      submitting = true;
      const installed = await api.importExtensionFromFile({ path: chosenPath });
      importModalOpen = false;
      expanded = true;
      activeTab = "extensions";
      await refreshAll();
      toasts.push(t.extInstalledToast(installed.name), "success", 3200);
    } catch (err) {
      if (err instanceof Error && /plugin|dialog/i.test(err.message)) {
        fileInputEl?.click();
        return;
      }
      modalError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      submitting = false;
    }
  }

  async function handleBrowserFileList(files: FileList | null) {
    const file = files?.[0];
    if (!file || submitting) return;
    submitting = true;
    modalError = null;
    panelError = null;
    try {
      const installed = await api.importExtensionBrowserFile(file);
      importModalOpen = false;
      expanded = true;
      activeTab = "extensions";
      await refreshAll();
      toasts.push(t.extInstalledToast(installed.name), "success", 3200);
    } catch (err) {
      modalError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      submitting = false;
      if (fileInputEl) {
        fileInputEl.value = "";
      }
    }
  }

  function handleDrop(e: DragEvent) {
    e.preventDefault();
    dragOver = false;
    if (submitting) return;
    void handleBrowserFileList(e.dataTransfer?.files ?? null);
  }

  async function handleRefreshRepo(repo: ExtensionRepoView) {
    if (refreshingRepoId !== null) return;
    refreshingRepoId = repo.id;
    panelError = null;
    try {
      const updated = await api.refreshExtensionRepo(repo.id);
      repos = repos.map((item) => (item.id === updated.id ? updated : item));
      toasts.push(t.extRepoRefreshedToast(updated.name), "success", 2600);
    } catch (err) {
      panelError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      refreshingRepoId = null;
    }
  }

  async function handleRemoveRepo(id: number) {
    panelError = null;
    try {
      await api.removeExtensionRepo(id);
      confirmDeleteRepoId = null;
      if (expandedRepoId === id) expandedRepoId = null;
      repos = repos.filter((item) => item.id !== id);
      toasts.push(t.extRepoRemovedToast, "info", 2200);
    } catch (err) {
      panelError = formatExtensionError(err, settingsStore.value.language);
    }
  }

  async function handleInstallRepoEntry(repo: ExtensionRepoView, entry: ExtensionRepoEntryView) {
    if (!entry.packageUrl || installingEntryKey !== null) return;
    const key = `${repo.id}:${entry.id}`;
    installingEntryKey = key;
    panelError = null;
    try {
      const installed = await api.importExtensionFromUrl(entry.packageUrl, repo.id);
      await refreshAll();
      activeTab = "extensions";
      toasts.push(t.extInstalledToast(installed.name), "success", 3000);
    } catch (err) {
      panelError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      installingEntryKey = null;
    }
  }

  async function handleToggleExtension(ext: InstalledExtensionView, enabled: boolean) {
    if (togglingExtId === ext.id) return;
    togglingExtId = ext.id;
    panelError = null;
    try {
      const updated = await api.setExtensionEnabled(ext.id, enabled);
      extensions = extensions.map((item) => (item.id === updated.id ? updated : item));
      if (!enabled && activeBrowseExtId === ext.id) {
        closeExtensionBrowser();
      }
    } catch (err) {
      panelError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      togglingExtId = null;
    }
  }

  async function handleUninstallExtension(id: number) {
    panelError = null;
    try {
      await api.removeInstalledExtension(id);
      confirmDeleteExtId = null;
      if (activeBrowseExtId === id) {
        closeExtensionBrowser();
      }
      extensions = extensions.filter((item) => item.id !== id);
      toasts.push(t.extRemovedToast, "info", 2200);
    } catch (err) {
      panelError = formatExtensionError(err, settingsStore.value.language);
    }
  }

  function closeExtensionBrowser() {
    activeBrowseExtId = null;
    browseQuery = "";
    browsePage = 1;
    browseError = null;
    browseCatalog = null;
    selectedDetails = null;
    selectedChapters = [];
  }

  async function loadExtensionCatalog(extensionId: number, page = 1, query = "") {
    activeBrowseExtId = extensionId;
    browsePage = page;
    browseLoading = true;
    browseError = null;
    selectedDetails = null;
    selectedChapters = [];
    try {
      const cleanQuery = query.trim();
      browseCatalog = cleanQuery
        ? await api.extensionSearch(extensionId, cleanQuery, page)
        : await api.extensionCatalog(extensionId, page);
    } catch (err) {
      browseCatalog = null;
      browseError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      browseLoading = false;
    }
  }

  async function openExtensionItem(extensionId: number, item: ExtensionCatalogItem) {
    detailsLoading = true;
    browseError = null;
    try {
      const [details, chapters] = await Promise.all([
        api.extensionMangaDetails(extensionId, item.id),
        api.extensionChapters(extensionId, item.id),
      ]);
      selectedDetails = details;
      selectedChapters = chapters;
    } catch (err) {
      browseError = formatExtensionError(err, settingsStore.value.language);
    } finally {
      detailsLoading = false;
    }
  }

  async function openExtensionHttpTarget(rawUrl: string) {
    if (!/^https?:\/\//i.test(rawUrl.trim())) return;
    try {
      const resolved = await api.resolveUrl(rawUrl);
      if (resolved.manga) {
        if (resolved.startAt) {
          router.goReader(resolved.manga.id, resolved.startAt.url);
        } else {
          router.goManga(resolved.manga.id);
        }
      }
    } catch (err) {
      browseError = formatExtensionError(err, settingsStore.value.language);
    }
  }

  function formatHost(raw: string): string {
    try {
      return new URL(raw).hostname.replace(/^www\./i, "");
    } catch {
      return raw;
    }
  }

  function formatSyncTimestamp(ts: number | null): string {
    if (!ts) return "";
    try {
      return new Date(ts * 1000).toLocaleString(settingsStore.locale, {
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return "";
    }
  }
</script>

<section
  class="flex flex-col gap-3 rounded-2xl border p-3.5"
  style="background-color: var(--surface); border-color: var(--border);"
>
  <!-- Compact Unified Header -->
  <div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
    <button
      type="button"
      onclick={() => {
        expanded = !expanded;
      }}
      class="flex min-w-0 flex-1 items-center gap-2.5 text-left"
      aria-expanded={expanded}
    >
      <div
        class="flex h-8 w-8 shrink-0 items-center justify-center rounded-xl border"
        style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--accent);"
      >
        <Package size={15} />
      </div>
      <div class="min-w-0 flex-1">
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="truncate text-xs font-semibold sm:text-sm">{t.extSectionTitle}</span>
          <span
            class="shrink-0 whitespace-nowrap rounded-full px-2 py-0.5 text-[10px] font-medium"
            style="background-color: var(--surface-hover); color: var(--text-muted);"
          >
            {t.extRepoCountLabel(repos.length)}
          </span>
          <span
            class="shrink-0 whitespace-nowrap rounded-full px-2 py-0.5 text-[10px] font-medium"
            style="background-color: var(--surface-hover); color: var(--text-muted);"
          >
            {t.extInstalledCountLabel(extensions.length)}
          </span>
        </div>
      </div>
      <ChevronDown
        size={15}
        class="chevron-rot shrink-0"
        data-open={expanded ? "true" : "false"}
        style="color: var(--text-muted);"
      />
    </button>

    <div class="grid w-full grid-cols-2 gap-2 sm:flex sm:w-auto sm:shrink-0 sm:flex-wrap sm:items-center sm:gap-1.5">
      <button
        type="button"
        use:pressable
        onclick={() => openImportModal("repo")}
        class="btn-3d btn-3d-subtle inline-flex min-h-[36px] items-center justify-center gap-1.5 whitespace-nowrap rounded-xl px-3 py-1.5 text-xs font-semibold"
        style="color: var(--text);"
      >
        <FolderGit2 size={13} class="shrink-0" />
        <span class="truncate">{t.extAddRepoBtn}</span>
      </button>

      <button
        type="button"
        use:pressable
        onclick={() => openImportModal("url")}
        class="btn-3d btn-3d-accent inline-flex min-h-[36px] items-center justify-center gap-1.5 whitespace-nowrap rounded-xl px-3 py-1.5 text-xs font-semibold"
      >
        <Plus size={13} class="shrink-0" />
        <span class="truncate">{t.extInstallBtn}</span>
      </button>
    </div>
  </div>

  <!-- Explicit Panel-Level Error Banner -->
  {#if panelError}
    <div
      transition:collapseReveal|local
      role="alert"
      class="flex items-start justify-between gap-2 rounded-xl border px-3 py-2.5 text-xs"
      style="border-color: color-mix(in srgb, var(--danger) 42%, var(--border)); background-color: rgba(239, 68, 68, 0.1);"
    >
      <div class="flex min-w-0 items-start gap-2">
        <AlertTriangle size={15} class="mt-0.5 shrink-0" style="color: var(--danger);" />
        <div class="min-w-0">
          <div class="font-semibold" style="color: var(--danger);">{panelError.title}</div>
          {#if panelError.detail}
            <div class="mt-0.5 break-words" style="color: var(--text-muted);">{panelError.detail}</div>
          {/if}
        </div>
      </div>
      <button
        type="button"
        onclick={() => (panelError = null)}
        class="shrink-0 rounded-lg p-1 opacity-70 hover:opacity-100"
        aria-label={t.cancel}
      >
        <X size={13} />
      </button>
    </div>
  {/if}

  <!-- Collapsible Repositories & Installed Extensions Body -->
  {#if expanded}
    <div transition:collapseReveal|local class="flex flex-col gap-3 border-t pt-3" style="border-color: var(--border);">
      <div class="flex items-center gap-1.5">
        <button
          type="button"
          onclick={() => (activeTab = "extensions")}
          class="rounded-xl px-3 py-1.5 text-xs font-semibold transition-colors"
          style="background-color: {activeTab === 'extensions'
            ? 'var(--accent-soft)'
            : 'var(--surface-subtle)'}; color: {activeTab === 'extensions'
            ? 'var(--accent)'
            : 'var(--text-muted)'};"
        >
          {t.extInstalledHeading} ({extensions.length})
        </button>
        <button
          type="button"
          onclick={() => (activeTab = "repos")}
          class="rounded-xl px-3 py-1.5 text-xs font-semibold transition-colors"
          style="background-color: {activeTab === 'repos'
            ? 'var(--accent-soft)'
            : 'var(--surface-subtle)'}; color: {activeTab === 'repos'
            ? 'var(--accent)'
            : 'var(--text-muted)'};"
        >
          {t.extRepositoriesHeading} ({repos.length})
        </button>
      </div>

      {#if loading}
        <div class="flex items-center justify-center py-4">
          <LatticeLoader size="sm" />
        </div>
      {:else if activeTab === "repos"}
        {#if repos.length === 0}
          <div
            class="rounded-xl border border-dashed py-6 text-center text-xs"
            style="border-color: var(--border); color: var(--text-muted);"
          >
            {t.extEmptyRepos}
          </div>
        {:else}
          <div class="flex flex-col gap-2">
            {#each repos as repo (repo.id)}
              {@const isRefreshing = refreshingRepoId === repo.id}
              {@const isRepoExpanded = expandedRepoId === repo.id}
              <article
                class="flex flex-col gap-2 rounded-xl border p-3"
                style="background-color: var(--surface-subtle); border-color: var(--border);"
              >
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <div class="min-w-0 flex-1">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <Globe size={13} class="shrink-0" style="color: var(--accent);" />
                      <h4 class="truncate text-xs font-semibold sm:text-sm">{repo.name}</h4>
                      <span
                        class="rounded px-1.5 py-0.5 text-[10px] font-medium"
                        style="background-color: var(--surface-hover); color: var(--text-muted);"
                      >
                        {t.extInstalledCountLabel(repo.extensionCount)}
                      </span>
                    </div>
                    <div class="mt-0.5 flex flex-wrap items-center gap-2 text-[11px]" style="color: var(--text-muted);">
                      <span class="truncate">{formatHost(repo.repoUrl)}</span>
                      {#if repo.lastSyncedAt}
                        <span>· {t.extLastSyncedLabel(formatSyncTimestamp(repo.lastSyncedAt))}</span>
                      {/if}
                    </div>
                  </div>

                  <div class="flex shrink-0 items-center gap-1">
                    {#if repo.entries.length > 0}
                      <button
                        type="button"
                        use:pressable
                        onclick={() => {
                          expandedRepoId = isRepoExpanded ? null : repo.id;
                        }}
                        class="btn-3d btn-3d-subtle inline-flex min-h-[32px] items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-medium"
                      >
                        <span>{isRepoExpanded ? t.extHideEntriesBtn : t.extBrowseEntriesBtn}</span>
                      </button>
                    {/if}

                    <button
                      type="button"
                      use:pressable
                      disabled={refreshingRepoId !== null}
                      onclick={() => void handleRefreshRepo(repo)}
                      class="btn-3d btn-3d-subtle flex h-8 w-8 items-center justify-center rounded-lg disabled:opacity-50"
                      style="color: var(--accent);"
                      title={t.extRefreshRepoBtn}
                      aria-label={t.extRefreshRepoBtn}
                    >
                      <RefreshCw size={13} class={isRefreshing ? "animate-spin" : ""} />
                    </button>

                    {#if confirmDeleteRepoId === repo.id}
                      <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex items-center gap-1">
                        <button
                          type="button"
                          use:pressable
                          onclick={() => void handleRemoveRepo(repo.id)}
                          class="btn-3d btn-3d-danger inline-flex min-h-[32px] items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-semibold"
                        >
                          <Check size={12} />
                          <span>{t.extRemoveBtn}</span>
                        </button>
                        <button
                          type="button"
                          use:pressable
                          onclick={() => (confirmDeleteRepoId = null)}
                          class="btn-3d btn-3d-subtle flex h-8 w-8 items-center justify-center rounded-lg"
                          aria-label={t.cancel}
                        >
                          <X size={12} />
                        </button>
                      </div>
                    {:else}
                      <button
                        type="button"
                        use:pressable
                        onclick={() => (confirmDeleteRepoId = repo.id)}
                        class="btn-3d btn-3d-subtle flex h-8 w-8 items-center justify-center rounded-lg"
                        style="color: var(--danger);"
                        title={t.extRemoveBtn}
                        aria-label={t.extRemoveBtn}
                      >
                        <Trash2 size={13} />
                      </button>
                    {/if}
                  </div>
                </div>

                {#if isRepoExpanded && repo.entries.length > 0}
                  <div
                    transition:collapseReveal|local
                    class="flex max-h-56 flex-col gap-1.5 overflow-y-auto border-t pt-2"
                    style="border-color: var(--border);"
                  >
                    {#each repo.entries as entry (entry.id)}
                      {@const entryKey = `${repo.id}:${entry.id}`}
                      {@const isInstalling = installingEntryKey === entryKey}
                      <div
                        class="flex items-center justify-between gap-2 rounded-lg border px-2.5 py-2 text-xs"
                        style="background-color: var(--surface); border-color: var(--border);"
                      >
                        <div class="min-w-0 flex-1">
                          <div class="flex flex-wrap items-center gap-1.5">
                            <span class="truncate font-semibold">{entry.name}</span>
                            <span
                              class="rounded px-1.5 py-0.5 text-[10px]"
                              style="background-color: var(--surface-hover); color: var(--text-muted);"
                            >
                              v{entry.version}
                            </span>
                            <span
                              class="rounded px-1.5 py-0.5 text-[10px] uppercase"
                              style="background-color: var(--surface-hover); color: var(--text-muted);"
                            >
                              {entry.language}
                            </span>
                            {#if !entry.hostSupported}
                              <span
                                class="rounded px-1.5 py-0.5 text-[10px] font-medium"
                                style="background-color: rgba(239, 68, 68, 0.14); color: var(--danger);"
                              >
                                {t.extUnsupportedOsBadge}
                              </span>
                            {/if}
                          </div>
                        </div>

                        {#if entry.packageUrl}
                          <button
                            type="button"
                            use:pressable
                            disabled={installingEntryKey !== null}
                            onclick={() => void handleInstallRepoEntry(repo, entry)}
                            class="btn-3d btn-3d-subtle inline-flex shrink-0 items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold disabled:opacity-50"
                            style="color: var(--accent);"
                          >
                            {#if isInstalling}
                              <LatticeLoader size="xs" tone="inherit" inline />
                            {:else}
                              <Download size={12} />
                            {/if}
                            <span>{t.extInstallEntryBtn}</span>
                          </button>
                        {/if}
                      </div>
                    {/each}
                  </div>
                {/if}
              </article>
            {/each}
          </div>
        {/if}
      {:else}
        {#if extensions.length === 0}
          <div
            class="rounded-xl border border-dashed py-6 text-center text-xs"
            style="border-color: var(--border); color: var(--text-muted);"
          >
            {t.extEmptyInstalled}
          </div>
        {:else}
          <div class="flex flex-col gap-2">
            {#each extensions as ext (ext.id)}
              {@const isBrowsing = activeBrowseExtId === ext.id}
              {@const canRun = ext.enabled && ext.hostStatus === "supported"}
              <article
                class="flex flex-col gap-2 rounded-xl border px-3 py-2.5 transition-opacity"
                style="background-color: var(--surface-subtle); border-color: var(--border); opacity: {ext.enabled ? 1 : 0.65};"
              >
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <div class="min-w-0 flex-1">
                    <div class="flex flex-wrap items-center gap-1.5">
                      <h4 class="truncate text-xs font-semibold sm:text-sm">{ext.name}</h4>
                      <span
                        class="rounded px-1.5 py-0.5 text-[10px] font-medium"
                        style="background-color: var(--surface-hover); color: var(--text-muted);"
                      >
                        v{ext.version}
                      </span>
                      <span
                        class="rounded px-1.5 py-0.5 text-[10px] uppercase"
                        style="background-color: var(--surface-hover); color: var(--text-muted);"
                      >
                        {ext.language}
                      </span>
                      {#if ext.hostStatus === "unsupported_os"}
                        <span
                          class="rounded px-1.5 py-0.5 text-[10px] font-semibold"
                          style="background-color: rgba(239, 68, 68, 0.14); color: var(--danger);"
                        >
                          {t.extUnsupportedOsBadge}
                        </span>
                      {/if}
                      {#if !ext.enabled}
                        <span
                          class="rounded px-1.5 py-0.5 text-[10px] font-medium"
                          style="background-color: var(--surface-hover); color: var(--text-muted);"
                        >
                          {t.extDisabledBadge}
                        </span>
                      {/if}
                    </div>
                    {#if ext.sourceUrl}
                      <div class="mt-0.5 truncate text-[11px]" style="color: var(--text-muted);">
                        {formatHost(ext.sourceUrl)}
                      </div>
                    {/if}
                  </div>

                  <div class="flex shrink-0 items-center gap-2">
                    {#if canRun}
                      <button
                        type="button"
                        use:pressable
                        onclick={() => {
                          if (isBrowsing) {
                            closeExtensionBrowser();
                          } else {
                            browseQuery = "";
                            void loadExtensionCatalog(ext.id, 1, "");
                          }
                        }}
                        class="btn-3d btn-3d-subtle inline-flex min-h-[32px] items-center gap-1 rounded-lg px-2.5 py-1 text-[11px] font-semibold"
                        style="color: var(--accent);"
                      >
                        <BookOpen size={12} />
                        <span>{isBrowsing ? t.extHideEntriesBtn : t.browseTitle}</span>
                      </button>
                    {/if}

                    <SquishSwitch
                      size="sm"
                      checked={ext.enabled}
                      disabled={togglingExtId === ext.id}
                      ariaLabel={t.extToggleAria}
                      onchange={(v) => void handleToggleExtension(ext, v)}
                    />

                    {#if confirmDeleteExtId === ext.id}
                      <div in:popoverPop|local={{ duration: 140, y: 0 }} class="flex items-center gap-1">
                        <button
                          type="button"
                          use:pressable
                          onclick={() => void handleUninstallExtension(ext.id)}
                          class="btn-3d btn-3d-danger inline-flex min-h-[32px] items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-semibold"
                        >
                          <Check size={12} />
                          <span>{t.extUninstallBtn}</span>
                        </button>
                        <button
                          type="button"
                          use:pressable
                          onclick={() => (confirmDeleteExtId = null)}
                          class="btn-3d btn-3d-subtle flex h-8 w-8 items-center justify-center rounded-lg"
                          aria-label={t.cancel}
                        >
                          <X size={12} />
                        </button>
                      </div>
                    {:else}
                      <button
                        type="button"
                        use:pressable
                        onclick={() => (confirmDeleteExtId = ext.id)}
                        class="btn-3d btn-3d-subtle flex h-8 w-8 items-center justify-center rounded-lg"
                        style="color: var(--danger);"
                        title={t.extUninstallBtn}
                        aria-label={t.extUninstallBtn}
                      >
                        <Trash2 size={13} />
                      </button>
                    {/if}
                  </div>
                </div>

                {#if isBrowsing}
                  <div
                    transition:collapseReveal|local
                    class="flex flex-col gap-2.5 border-t pt-2.5"
                    style="border-color: var(--border);"
                  >
                    <form
                      onsubmit={(e) => {
                        e.preventDefault();
                        void loadExtensionCatalog(ext.id, 1, browseQuery);
                      }}
                      class="flex items-center gap-1.5"
                    >
                      <input
                        type="search"
                        bind:value={browseQuery}
                        placeholder={t.browseSearchPlaceholder}
                        class="min-h-[34px] min-w-0 flex-1 rounded-lg border px-2.5 py-1 text-xs outline-none"
                        style="background-color: var(--surface); border-color: var(--border); color: var(--text);"
                      />
                      <button
                        type="submit"
                        use:pressable
                        disabled={browseLoading}
                        class="btn-3d btn-3d-accent inline-flex min-h-[34px] shrink-0 items-center gap-1 rounded-lg px-3 py-1 text-xs font-semibold disabled:opacity-50"
                      >
                        <Search size={12} />
                        <span>{t.browseSearchBtn}</span>
                      </button>
                    </form>

                    {#if browseError}
                      <div
                        role="alert"
                        class="flex items-start gap-2 rounded-lg border px-2.5 py-2 text-xs"
                        style="border-color: color-mix(in srgb, var(--danger) 42%, var(--border)); background-color: rgba(239, 68, 68, 0.1);"
                      >
                        <AlertTriangle size={14} class="mt-0.5 shrink-0" style="color: var(--danger);" />
                        <div class="min-w-0 flex-1">
                          <div class="font-semibold" style="color: var(--danger);">{browseError.title}</div>
                          {#if browseError.detail}
                            <div class="mt-0.5 break-words" style="color: var(--text-muted);">{browseError.detail}</div>
                          {/if}
                        </div>
                      </div>
                    {/if}

                    {#if browseLoading || detailsLoading}
                      <div class="flex items-center justify-center py-4">
                        <LatticeLoader size="sm" />
                      </div>
                    {:else if selectedDetails}
                      <div class="flex flex-col gap-2 rounded-lg border p-2.5" style="background-color: var(--surface); border-color: var(--border);">
                        <div class="flex items-center justify-between gap-2">
                          <button
                            type="button"
                            onclick={() => {
                              selectedDetails = null;
                              selectedChapters = [];
                            }}
                            class="inline-flex items-center gap-1 text-[11px] font-semibold"
                            style="color: var(--accent);"
                          >
                            <ArrowLeft size={12} />
                            <span>{t.back}</span>
                          </button>
                          {#if /^https?:\/\//i.test(selectedDetails.url)}
                            <button
                              type="button"
                              onclick={() => void openExtensionHttpTarget(selectedDetails!.url)}
                              class="btn-3d btn-3d-accent rounded-lg px-2.5 py-1 text-[11px] font-semibold"
                            >
                              {t.open}
                            </button>
                          {/if}
                        </div>

                        <div class="flex flex-wrap items-center gap-1.5">
                          <h5 class="text-xs font-bold">{selectedDetails.title}</h5>
                          {#if selectedDetails.ageRating}
                            <span class="rounded px-1.5 py-0.5 text-[10px] font-medium" style="background-color: var(--surface-hover); color: var(--text-muted);">
                              {selectedDetails.ageRating}
                            </span>
                          {/if}
                          {#if selectedDetails.scanlationGroup}
                            <span class="rounded px-1.5 py-0.5 text-[10px]" style="background-color: var(--surface-hover); color: var(--text-muted);">
                              {selectedDetails.scanlationGroup}
                            </span>
                          {/if}
                        </div>

                        {#if selectedDetails.description}
                          <p class="line-clamp-3 text-[11px]" style="color: var(--text-muted);">
                            {selectedDetails.description}
                          </p>
                        {/if}

                        <div class="text-[11px] font-semibold">
                          {t.chaptersHeading} ({selectedChapters.length})
                        </div>
                        <div class="flex max-h-48 flex-col gap-1 overflow-y-auto">
                          {#each selectedChapters as ch (ch.id)}
                            <div
                              class="flex items-center justify-between gap-2 rounded-lg border px-2 py-1.5 text-[11px]"
                              style="background-color: var(--surface-subtle); border-color: var(--border);"
                            >
                              <span class="min-w-0 flex-1 truncate font-medium">{ch.name}</span>
                              <div class="flex shrink-0 items-center gap-1.5">
                                {#if ch.accessState === "locked"}
                                  <Lock size={11} style="color: var(--danger);" />
                                {:else if ch.accessState === "wait_free"}
                                  <Clock size={11} style="color: var(--accent);" />
                                {/if}
                                {#if /^https?:\/\//i.test(ch.url) && ch.accessState === "free"}
                                  <button
                                    type="button"
                                    onclick={() => void openExtensionHttpTarget(ch.url)}
                                    class="rounded px-2 py-0.5 text-[10px] font-semibold"
                                    style="background-color: var(--accent-soft); color: var(--accent);"
                                  >
                                    {t.open}
                                  </button>
                                {/if}
                              </div>
                            </div>
                          {/each}
                        </div>
                      </div>
                    {:else if browseCatalog}
                      {#if browseCatalog.items.length === 0}
                        <div class="rounded-lg border border-dashed py-4 text-center text-xs" style="border-color: var(--border); color: var(--text-muted);">
                          <div class="font-medium">{t.browseEmptyTitle}</div>
                          <div class="mt-0.5 text-[11px]">{t.browseEmptyDesc}</div>
                        </div>
                      {:else}
                        <div class="flex max-h-56 flex-col gap-1.5 overflow-y-auto">
                          {#each browseCatalog.items as item (item.id)}
                            <button
                              type="button"
                              onclick={() => void openExtensionItem(ext.id, item)}
                              class="flex items-center justify-between gap-2 rounded-lg border px-2.5 py-2 text-left text-xs transition-colors hover:opacity-90"
                              style="background-color: var(--surface); border-color: var(--border);"
                            >
                              <div class="min-w-0 flex-1">
                                <div class="truncate font-semibold">{item.title}</div>
                                <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-[10px]" style="color: var(--text-muted);">
                                  {#if item.latestChapter}
                                    <span>{item.latestChapter}</span>
                                  {/if}
                                  {#if item.ageRating}
                                    <span class="rounded px-1 py-0.5" style="background-color: var(--surface-hover);">{item.ageRating}</span>
                                  {/if}
                                  {#if item.scanlationGroup}
                                    <span>{item.scanlationGroup}</span>
                                  {/if}
                                </div>
                              </div>
                            </button>
                          {/each}
                        </div>

                        <div class="flex items-center justify-between gap-2 pt-1 text-[11px]">
                          <button
                            type="button"
                            disabled={browsePage <= 1 || browseLoading}
                            onclick={() => void loadExtensionCatalog(ext.id, browsePage - 1, browseQuery)}
                            class="btn-3d btn-3d-subtle rounded-lg px-2.5 py-1 disabled:opacity-40"
                          >
                            {t.browsePrevPage}
                          </button>
                          <span style="color: var(--text-muted);">
                            {t.browsePageIndicator(browseCatalog.page, browseCatalog.totalPages)}
                          </span>
                          <button
                            type="button"
                            disabled={!browseCatalog.hasNext || browseLoading}
                            onclick={() => void loadExtensionCatalog(ext.id, browsePage + 1, browseQuery)}
                            class="btn-3d btn-3d-subtle rounded-lg px-2.5 py-1 disabled:opacity-40"
                          >
                            {t.browseNextPage}
                          </button>
                        </div>
                      {/if}
                    {/if}
                  </div>
                {/if}
              </article>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</section>

<!-- Unified Import Modal (Repository URL | Direct URL | Local File) -->
{#if importModalOpen}
  <div
    class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
    style="padding-top: max(1rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right);"
    role="dialog"
    aria-modal="true"
    aria-labelledby="ext-import-modal-title"
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      transition:backdropFade|local
      onclick={closeImportModal}
      class="modal-backdrop fixed inset-0"
    ></div>

    <div
      transition:adaptiveOverlay|local={{ isMobile: deviceEnv.layoutTier === "compact" }}
      class="modal-cq relative z-10 flex max-h-[calc(100dvh-1.5rem-var(--safe-top))] w-full max-w-md flex-col gap-4 overflow-y-auto overscroll-contain rounded-t-3xl border-t p-5 sm:max-h-[calc(100dvh-2rem-var(--safe-top)-var(--safe-bottom))] sm:rounded-2xl sm:border"
      style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-lg); padding-bottom: max(1.25rem, var(--safe-bottom));"
    >
      <div class="sheet-handle -mt-2 sm:hidden" aria-hidden="true"></div>

      <div class="flex items-center justify-between gap-2">
        <h3 id="ext-import-modal-title" class="text-base font-bold">{t.extImportModalTitle}</h3>
        <button
          type="button"
          disabled={submitting}
          onclick={closeImportModal}
          class="gpu-press flex h-9 w-9 items-center justify-center rounded-xl opacity-70 hover:opacity-100 disabled:opacity-40"
          aria-label={t.cancel}
        >
          <X size={16} />
        </button>
      </div>

      <!-- 3-Way Unified Input Mode Switcher -->
      <div
        class="grid grid-cols-3 gap-1 rounded-xl border p-1"
        style="background-color: var(--surface-subtle); border-color: var(--border);"
        role="tablist"
      >
        <button
          type="button"
          role="tab"
          aria-selected={importMode === "repo"}
          onclick={() => {
            importMode = "repo";
            modalError = null;
          }}
          class="flex items-center justify-center gap-1 rounded-lg px-2 py-2 text-[11px] font-semibold transition-colors"
          style="background-color: {importMode === 'repo'
            ? 'var(--surface)'
            : 'transparent'}; color: {importMode === 'repo'
            ? 'var(--accent)'
            : 'var(--text-muted)'};"
        >
          <FolderGit2 size={13} />
          <span class="truncate">{t.extModeRepo}</span>
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={importMode === "url"}
          onclick={() => {
            importMode = "url";
            modalError = null;
          }}
          class="flex items-center justify-center gap-1 rounded-lg px-2 py-2 text-[11px] font-semibold transition-colors"
          style="background-color: {importMode === 'url'
            ? 'var(--surface)'
            : 'transparent'}; color: {importMode === 'url'
            ? 'var(--accent)'
            : 'var(--text-muted)'};"
        >
          <Link2 size={13} />
          <span class="truncate">{t.extModeUrl}</span>
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={importMode === "file"}
          onclick={() => {
            importMode = "file";
            modalError = null;
          }}
          class="flex items-center justify-center gap-1 rounded-lg px-2 py-2 text-[11px] font-semibold transition-colors"
          style="background-color: {importMode === 'file'
            ? 'var(--surface)'
            : 'transparent'}; color: {importMode === 'file'
            ? 'var(--accent)'
            : 'var(--text-muted)'};"
        >
          <FileUp size={13} />
          <span class="truncate">{t.extModeFile}</span>
        </button>
      </div>

      <!-- Explicit Modal Error Banner -->
      {#if modalError}
        <div
          role="alert"
          class="flex items-start gap-2 rounded-xl border px-3 py-2.5 text-xs"
          style="border-color: color-mix(in srgb, var(--danger) 42%, var(--border)); background-color: rgba(239, 68, 68, 0.1);"
        >
          <AlertTriangle size={15} class="mt-0.5 shrink-0" style="color: var(--danger);" />
          <div class="min-w-0 flex-1">
            <div class="font-semibold" style="color: var(--danger);">{modalError.title}</div>
            {#if modalError.detail}
              <div class="mt-0.5 break-words" style="color: var(--text-muted);">{modalError.detail}</div>
            {/if}
          </div>
        </div>
      {/if}

      {#if importMode === "repo"}
        <form
          onsubmit={(e) => {
            e.preventDefault();
            void submitRepoImport();
          }}
          class="flex flex-col gap-3"
        >
          <label class="flex flex-col gap-1 text-xs">
            <span class="font-medium">{t.extRepoUrlLabel}</span>
            <input
              type="url"
              required
              bind:value={repoUrlInput}
              placeholder={t.extRepoUrlPlaceholder}
              class="min-h-[42px] rounded-xl border px-3 py-2 text-xs outline-none"
              style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text);"
            />
          </label>

          <label class="flex flex-col gap-1 text-xs">
            <span class="font-medium">{t.extRepoNameLabel}</span>
            <input
              type="text"
              bind:value={repoNameInput}
              placeholder={t.extRepoNamePlaceholder}
              class="min-h-[42px] rounded-xl border px-3 py-2 text-xs outline-none"
              style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text);"
            />
          </label>

          <div class="modal-footer-stack flex justify-end gap-2 pt-1">
            <button
              type="button"
              use:pressable
              disabled={submitting}
              onclick={closeImportModal}
              class="btn-3d btn-3d-subtle min-h-[42px] rounded-xl px-4 py-2 text-xs font-medium"
            >
              {t.cancel}
            </button>
            <button
              type="submit"
              use:pressable
              disabled={submitting || !repoUrlInput.trim()}
              class="btn-3d btn-3d-accent inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
            >
              {#if submitting}
                <LatticeLoader size="xs" tone="inherit" inline />
              {/if}
              <span>{t.extAddRepoBtn}</span>
            </button>
          </div>
        </form>
      {:else if importMode === "url"}
        <form
          onsubmit={(e) => {
            e.preventDefault();
            void submitDirectUrlImport();
          }}
          class="flex flex-col gap-3"
        >
          <label class="flex flex-col gap-1 text-xs">
            <span class="font-medium">{t.extDirectUrlLabel}</span>
            <input
              type="url"
              required
              bind:value={directUrlInput}
              placeholder={t.extDirectUrlPlaceholder}
              class="min-h-[42px] rounded-xl border px-3 py-2 text-xs outline-none"
              style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text);"
            />
          </label>

          <div class="modal-footer-stack flex justify-end gap-2 pt-1">
            <button
              type="button"
              use:pressable
              disabled={submitting}
              onclick={closeImportModal}
              class="btn-3d btn-3d-subtle min-h-[42px] rounded-xl px-4 py-2 text-xs font-medium"
            >
              {t.cancel}
            </button>
            <button
              type="submit"
              use:pressable
              disabled={submitting || !directUrlInput.trim()}
              class="btn-3d btn-3d-accent inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
            >
              {#if submitting}
                <LatticeLoader size="xs" tone="inherit" inline />
              {/if}
              <span>{t.extInstallBtn}</span>
            </button>
          </div>
        </form>
      {:else}
        <div
          role="region"
          ondragover={(e) => {
            e.preventDefault();
            dragOver = true;
          }}
          ondragleave={() => {
            dragOver = false;
          }}
          ondrop={handleDrop}
          class="flex flex-col items-center justify-center gap-3 rounded-2xl border-2 border-dashed px-4 py-7 text-center transition-colors"
          style="border-color: {dragOver ? 'var(--accent)' : 'var(--border)'}; background-color: {dragOver
            ? 'var(--accent-soft)'
            : 'var(--surface-subtle)'};"
        >
          <FileUp size={24} style="color: var(--accent);" />
          <div class="text-xs font-medium">{t.extLocalFileHint}</div>
          <div class="text-[11px]" style="color: var(--text-muted);">{t.extDropFileHint}</div>

          <button
            type="button"
            use:pressable
            disabled={submitting}
            onclick={() => void pickLocalPackage()}
            class="btn-3d btn-3d-accent inline-flex min-h-[40px] items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold disabled:opacity-50"
          >
            {#if submitting}
              <LatticeLoader size="xs" tone="inherit" inline />
            {:else}
              <FileUp size={14} />
            {/if}
            <span>{t.extChooseFileBtn}</span>
          </button>

          <input
            bind:this={fileInputEl}
            type="file"
            accept=".json,.zip,.wasm,.aix,.js,.mjs,.cjs,.ts,.stt,.lua,.apk,.cs3,.dex,application/json,application/zip,application/wasm"
            class="hidden"
            onchange={(e) => void handleBrowserFileList((e.currentTarget as HTMLInputElement).files)}
          />
        </div>

        <div class="flex justify-end">
          <button
            type="button"
            use:pressable
            disabled={submitting}
            onclick={closeImportModal}
            class="btn-3d btn-3d-subtle min-h-[40px] rounded-xl px-4 py-2 text-xs font-medium"
          >
            {t.cancel}
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}
