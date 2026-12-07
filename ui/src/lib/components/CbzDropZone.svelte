<script lang="ts">
  import { ChevronDown, FileArchive, FolderOpen, Upload } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError } from "../api";
  import {
    BROWSER_FILE_ACCEPT,
    isBackupFilename,
    shouldUploadBrowserFile,
  } from "../comicFormats";
  import { badgePop, popoverPop, pressable } from "../motion";
  import { libraryCache } from "../stores/libraryCache.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { MangaView, TachibkBackupPreview, TachibkImportReport } from "../types";
  import LatticeLoader from "./LatticeLoader.svelte";
  import TachibkImportModal from "./TachibkImportModal.svelte";

  let {
    targetMangaId = null,
    compact = false,
    onImported,
    onBackupImported,
  }: {
    targetMangaId?: number | null;
    compact?: boolean;
    onImported?: (manga: MangaView) => void;
    onBackupImported?: (report: TachibkImportReport) => void;
  } = $props();

  let importing = $state(false);
  let menuOpen = $state(false);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let folderInputEl = $state<HTMLInputElement | null>(null);
  let menuRootEl = $state<HTMLDivElement | null>(null);
  let backupPreview = $state<TachibkBackupPreview | null>(null);

  const t = $derived(settingsStore.t);
  const importMangaLabel = $derived(() => t.importMangaBtn);
  const importFilesLabel = $derived(() => t.importFilesOption || t.cbzPickBtn);
  const importFolderLabel = $derived(() => t.importFolderOption || t.cbzPickFolderBtn);

  function showImportError(err: unknown) {
    const formatted = formatAppError(err, settingsStore.value.language);
    const message =
      formatted.title && !formatted.detail.toLowerCase().includes(formatted.title.toLowerCase())
        ? `${formatted.title}: ${formatted.detail}`
        : formatted.detail;
    toasts.push(message, "error", 5000);
  }

  onMount(() => {
    const unregisterBack = router.registerBackInterceptor(() => {
      if (menuOpen) {
        menuOpen = false;
        return true;
      }
      return false;
    });

    const onDocPointerDown = (e: PointerEvent) => {
      if (!menuOpen) return;
      if (menuRootEl && e.target instanceof Node && menuRootEl.contains(e.target)) {
        return;
      }
      menuOpen = false;
    };

    document.addEventListener("pointerdown", onDocPointerDown);

    return () => {
      unregisterBack();
      document.removeEventListener("pointerdown", onDocPointerDown);
    };
  });

  async function finishImport(manga: MangaView) {
    libraryCache.invalidate();
    toasts.push(t.cbzImportedToast(manga.title, manga.chapters.length), "success", 3000);
    if (onImported) {
      onImported(manga);
    } else {
      router.goManga(manga.id);
    }
  }

  function handleBackupImportComplete(report: TachibkImportReport) {
    backupPreview = null;
    libraryCache.invalidate();
    const matchedTotal = report.linkedLocalCount + report.updatedExistingCount;
    toasts.push(
      t.tachibkImportedToast(matchedTotal, report.createdCatalogCount, report.syncedChaptersRead),
      "success",
      4200
    );
    onBackupImported?.(report);
  }

  function handlePickFilesClick() {
    menuOpen = false;
    if (importing) return;
    fileInputEl?.click();
  }

  function handlePickFolderClick(e?: MouseEvent) {
    e?.stopPropagation();
    menuOpen = false;
    if (importing) return;
    folderInputEl?.click();
  }

  async function handleBrowserFileChange(e: Event, isFolderInput = false) {
    const input = e.currentTarget as HTMLInputElement;
    const rawFiles = Array.from(input.files ?? []);
    input.value = "";
    if (rawFiles.length === 0 || importing) return;

    const files = rawFiles.filter((f) => shouldUploadBrowserFile(f, isFolderInput));
    if (files.length === 0) {
      toasts.push(t.cbzNoSupportedFilesToast, "error", 3800);
      return;
    }

    importing = true;
    try {
      const backupFile =
        !compact && !isFolderInput
          ? files.find((f) => isBackupFilename(f.name) || (files.length === 1 && f.name.toLowerCase().endsWith(".gz")))
          : undefined;
      const comicFiles = backupFile ? files.filter((f) => f !== backupFile) : files;

      if (comicFiles.length > 0) {
        const manga = await api.importCbzBrowserFiles(comicFiles, targetMangaId);
        if (backupFile) {
          libraryCache.invalidate();
          toasts.push(t.cbzImportedToast(manga.title, manga.chapters.length), "success", 3000);
        } else {
          await finishImport(manga);
        }
      }

      if (backupFile) {
        const preview = await api.uploadTachibkBrowserFile(backupFile);
        backupPreview = preview;
      }
    } catch (err) {
      showImportError(err);
    } finally {
      importing = false;
    }
  }
</script>

<input
  bind:this={fileInputEl}
  type="file"
  accept={BROWSER_FILE_ACCEPT}
  multiple
  onchange={(e) => void handleBrowserFileChange(e, false)}
  class="hidden"
/>

<input
  bind:this={folderInputEl}
  type="file"
  webkitdirectory
  multiple
  onchange={(e) => void handleBrowserFileChange(e, true)}
  class="hidden"
/>

{#if compact}
  <div class="inline-flex flex-wrap items-center gap-1.5">
    <button
      type="button"
      use:pressable
      disabled={importing}
      onclick={handlePickFilesClick}
      class="btn-3d btn-3d-subtle inline-flex items-center gap-1.5 rounded-xl px-3 py-1.5 text-xs font-semibold disabled:opacity-55"
      style="background-color: var(--accent-soft); border-color: var(--accent); color: var(--accent);"
    >
      {#if importing}
        <LatticeLoader size="xs" status="loading" tone="inherit" inline />
        <span>{t.cbzImporting}</span>
      {:else}
        <FileArchive size={14} />
        <span>{t.cbzAddChaptersBtn}</span>
      {/if}
    </button>
    {#if !importing}
      <span transition:badgePop|local class="inline-flex">
        <button
          type="button"
          use:pressable
          onclick={(e) => handlePickFolderClick(e)}
          class="btn-3d btn-3d-surface inline-flex items-center gap-1 rounded-xl px-2.5 py-1.5 text-xs font-medium"
          title={t.cbzPickFolderBtn}
        >
          <FolderOpen size={13} />
          <span>{t.cbzPickFolderBtn}</span>
        </button>
      </span>
    {/if}
  </div>
{:else}
  <div bind:this={menuRootEl} class="relative inline-flex">
    <button
      type="button"
      use:pressable={!importing}
      disabled={importing}
      aria-expanded={menuOpen}
      aria-haspopup="menu"
      onclick={() => {
        if (importing) return;
        menuOpen = !menuOpen;
      }}
      class="btn-3d btn-3d-surface inline-flex min-h-[38px] items-center gap-2 rounded-xl px-3.5 py-1.5 text-xs font-semibold disabled:opacity-55"
    >
      {#if importing}
        <LatticeLoader size="xs" status="loading" tone="accent" inline />
        <span>{t.cbzImporting}</span>
      {:else}
        <Upload size={15} style="color: var(--accent);" />
        <span>{importMangaLabel()}</span>
        <ChevronDown
          size={13}
          class="chevron-rot opacity-65"
          data-open={menuOpen ? "true" : "false"}
        />
      {/if}
    </button>

    {#if menuOpen && !importing}
      <div
        transition:popoverPop|local={{ duration: 150, y: -4 }}
        role="menu"
        class="glass-chrome absolute top-full left-0 z-30 mt-2 flex min-w-44 flex-col gap-1 rounded-xl border p-1.5 shadow-lg"
        style="border-color: var(--border);"
      >
        <button
          type="button"
          role="menuitem"
          use:pressable
          onclick={handlePickFilesClick}
          class="btn-3d btn-3d-subtle flex min-h-[38px] w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-xs font-semibold"
          style="background-color: var(--surface); border-color: transparent;"
        >
          <FileArchive size={14} style="color: var(--accent);" />
          <span>{importFilesLabel()}</span>
        </button>
        <button
          type="button"
          role="menuitem"
          use:pressable
          onclick={(e) => handlePickFolderClick(e)}
          class="btn-3d btn-3d-subtle flex min-h-[38px] w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-xs font-semibold"
          style="background-color: var(--surface); border-color: transparent;"
        >
          <FolderOpen size={14} style="color: var(--text-muted);" />
          <span>{importFolderLabel()}</span>
        </button>
      </div>
    {/if}
  </div>
{/if}

<TachibkImportModal
  preview={backupPreview}
  onClose={() => {
    backupPreview = null;
  }}
  onImported={handleBackupImportComplete}
/>
