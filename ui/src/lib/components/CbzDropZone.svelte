<script lang="ts">
  import { ChevronDown, FileArchive, FolderOpen, Upload } from "lucide-svelte";
  import { onMount } from "svelte";
  import { api, formatAppError } from "../api";
  import {
    BROWSER_FILE_ACCEPT,
    isBackupFilename,
    shouldUploadBrowserFile,
  } from "../comicFormats";
  import { badgePop, glassMenu, pressable } from "../motion";
  import { bodyPortal } from "../portal";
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
    inlineButtons = false,
    onImported,
    onBackupImported,
  }: {
    targetMangaId?: number | null;
    compact?: boolean;
    inlineButtons?: boolean;
    onImported?: (manga: MangaView) => void;
    onBackupImported?: (report: TachibkImportReport) => void;
  } = $props();

  let importing = $state(false);
  let menuOpen = $state(false);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let folderInputEl = $state<HTMLInputElement | null>(null);
  let menuRootEl = $state<HTMLDivElement | null>(null);
  let triggerBtnEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let menuPos = $state({ top: 0, left: 0, openUp: false });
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

  function positionMenu() {
    if (!triggerBtnEl || typeof window === "undefined") return;
    const rect = triggerBtnEl.getBoundingClientRect();
    const menuWidth = 196;
    const estHeight = 104;
    const openUp = rect.bottom + estHeight + 12 > window.innerHeight && rect.top > estHeight + 12;
    const left = Math.max(12, Math.min(rect.left, window.innerWidth - menuWidth - 12));
    const top = openUp
      ? Math.max(12, rect.top - estHeight - 8)
      : Math.min(window.innerHeight - estHeight - 12, rect.bottom + 8);
    menuPos = { top, left, openUp };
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
      if (
        e.target instanceof Node &&
        ((menuRootEl && menuRootEl.contains(e.target)) || (menuEl && menuEl.contains(e.target)))
      ) {
        return;
      }
      menuOpen = false;
    };

    const closeOnViewportChange = () => {
      if (menuOpen) menuOpen = false;
    };

    document.addEventListener("pointerdown", onDocPointerDown);
    window.addEventListener("resize", closeOnViewportChange, { passive: true });
    window.addEventListener("scroll", closeOnViewportChange, true);

    return () => {
      unregisterBack();
      document.removeEventListener("pointerdown", onDocPointerDown);
      window.removeEventListener("resize", closeOnViewportChange);
      window.removeEventListener("scroll", closeOnViewportChange, true);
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
          ? files.find(
              (f) =>
                isBackupFilename(f.name) ||
                (files.length === 1 && f.name.toLowerCase().endsWith(".gz"))
            )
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
  <div class="inline-flex flex-wrap items-center gap-2">
    <button
      type="button"
      use:pressable
      disabled={importing}
      onclick={handlePickFilesClick}
      class="btn-primary press-spring h-9 rounded-[12px] px-3 text-[12px] disabled:opacity-50"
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
          class="btn-secondary press-spring h-9 rounded-[12px] px-3 text-[12px]"
        >
          <FolderOpen size={13} />
          <span>{t.cbzPickFolderBtn}</span>
        </button>
      </span>
    {/if}
  </div>
{:else if inlineButtons}
  <div class="grid w-full grid-cols-2 gap-2">
    <button
      type="button"
      use:pressable={!importing}
      disabled={importing}
      onclick={handlePickFilesClick}
      class="btn-primary press-spring h-10 rounded-[12px] px-3 text-[13px] disabled:opacity-50"
    >
      {#if importing}
        <LatticeLoader size="xs" status="loading" tone="inherit" inline />
        <span class="truncate">{t.cbzImporting}</span>
      {:else}
        <FileArchive size={15} class="shrink-0" />
        <span class="truncate">{importFilesLabel()}</span>
      {/if}
    </button>
    <button
      type="button"
      use:pressable={!importing}
      disabled={importing}
      onclick={(e) => handlePickFolderClick(e)}
      class="btn-secondary press-spring h-10 rounded-[12px] px-3 text-[13px] disabled:opacity-50"
    >
      <FolderOpen size={15} class="shrink-0" />
      <span class="truncate">{importFolderLabel()}</span>
    </button>
  </div>
{:else}
  <div bind:this={menuRootEl} class="relative inline-flex">
    <button
      bind:this={triggerBtnEl}
      type="button"
      use:pressable={!importing}
      disabled={importing}
      aria-expanded={menuOpen}
      aria-haspopup="menu"
      onclick={() => {
        if (importing) return;
        if (!menuOpen) positionMenu();
        menuOpen = !menuOpen;
      }}
      class="btn-secondary press-spring h-10 rounded-[12px] px-3.5 text-[13px] disabled:opacity-50"
    >
      {#if importing}
        <LatticeLoader size="xs" status="loading" tone="inherit" inline />
        <span>{t.cbzImporting}</span>
      {:else}
        <Upload size={15} />
        <span>{importMangaLabel()}</span>
        <ChevronDown size={14} class="chevron-rot" data-open={menuOpen} />
      {/if}
    </button>

    {#if menuOpen && !importing}
      <div
        bind:this={menuEl}
        use:bodyPortal={{ zIndex: 65, lockScroll: false }}
        transition:glassMenu|local={{ origin: menuPos.openUp ? "bottom left" : "top left", duration: 200 }}
        role="menu"
        class="glass-menu fixed flex min-w-[188px] flex-col overflow-hidden rounded-[18px] py-1.5"
        style="top: {menuPos.top}px; left: {menuPos.left}px;"
      >
        <button
          type="button"
          role="menuitem"
          use:pressable
          onclick={handlePickFilesClick}
          class="press-spring flex min-h-[42px] w-full items-center gap-2.5 px-4 py-2 text-left text-[13px] font-semibold"
          style="color: var(--text);"
        >
          <FileArchive size={15} />
          <span>{importFilesLabel()}</span>
        </button>
        <div class="mx-3 h-px" style="background-color: var(--divider);"></div>
        <button
          type="button"
          role="menuitem"
          use:pressable
          onclick={(e) => handlePickFolderClick(e)}
          class="press-spring flex min-h-[42px] w-full items-center gap-2.5 px-4 py-2 text-left text-[13px] font-semibold"
          style="color: var(--text);"
        >
          <FolderOpen size={15} />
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
