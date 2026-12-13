<script lang="ts">
  import {
    AlertCircle,
    CheckCircle2,
    Download,
    ExternalLink,
    X,
  } from "lucide-svelte";
  import { collapseReveal, createOverlayGuard, pressable } from "../motion";
  import { appReleaseStore } from "../stores/appRelease.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import GlassSheet from "./GlassSheet.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";

  const t = $derived(settingsStore.t);
  const release = $derived(appReleaseStore.release);
  const progress = $derived(appReleaseStore.progress);
  const modalGuard = createOverlayGuard(180);

  function dismissSafely() {
    if (appReleaseStore.installing || !modalGuard.canAct()) return;
    modalGuard.lock();
    appReleaseStore.dismissPrompt();
  }

  function formatMb(bytes: number): string {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  const percent = $derived(() => {
    if (!progress) return 0;
    if (progress.stage !== "downloading") return 100;
    if (!progress.totalBytes || progress.totalBytes <= 0) return 0;
    return Math.min(100, Math.round((progress.downloadedBytes / progress.totalBytes) * 100));
  });

  const stageLabel = $derived(() => {
    if (!progress) return "";
    switch (progress.stage) {
      case "downloading":
        return t.updateStageDownloading;
      case "verifying":
        return t.updateStageVerifying;
      case "backing_up":
        return t.updateStageBackingUp;
      case "installing":
        return t.updateStageInstalling;
    }
  });
</script>

<GlassSheet open={appReleaseStore.promptOpen && Boolean(release)} onClose={dismissSafely} zIndex={75}>
  {#if release}
    <div class="flex flex-col gap-4 px-4 pt-1 pb-2">
      <div class="flex items-start justify-between gap-3">
        <div class="flex items-center gap-2.5">
          <span class="icon-tile">
            <Download size={17} />
          </span>
          <div>
            <h2 class="text-[16px] font-bold leading-snug" style="color: var(--text);">
              {t.releaseAvailableBanner(release.latestVersion)}
            </h2>
            <div class="mt-0.5 flex flex-wrap items-center gap-1.5 text-[12px]" style="color: var(--text-muted);">
              <span>v{release.currentVersion} → v{release.latestVersion}</span>
              {#if release.downloadSize}
                <span>•</span>
                <span>{formatMb(release.downloadSize)}</span>
              {/if}
            </div>
          </div>
        </div>

        {#if !appReleaseStore.installing}
          <button
            type="button"
            use:pressable
            onclick={dismissSafely}
            aria-label={t.dismissUpdate}
            class="press-spring flex h-9 w-9 items-center justify-center rounded-full"
            style="background-color: var(--chip-bg); color: var(--text);"
          >
            <X size={16} />
          </button>
        {/if}
      </div>

      {#if appReleaseStore.installing && progress}
        <div transition:collapseReveal|local class="flex flex-col gap-2">
          <div class="flex items-center justify-between text-[12px] font-medium">
            <LatticeLoader size="xs" label={stageLabel()} showTimer inline />
            {#if progress.stage === "downloading" && progress.totalBytes}
              <span style="color: var(--text-muted);">
                {formatMb(progress.downloadedBytes)} / {formatMb(progress.totalBytes)} ({percent()}%)
              </span>
            {:else if progress.stage === "downloading" && progress.downloadedBytes > 0}
              <span style="color: var(--text-muted);">{formatMb(progress.downloadedBytes)}</span>
            {/if}
          </div>

          <div class="h-2 w-full overflow-hidden rounded-full" style="background-color: var(--icon-tile);">
            <div
              class="h-full w-full origin-left rounded-full transition-transform duration-150"
              style="transform: scaleX({Math.max(0, Math.min(1, percent() / 100))}); background-color: var(--primary-fill);"
            ></div>
          </div>
        </div>
      {/if}

      {#if appReleaseStore.installStatus === "permission_required"}
        <div
          transition:collapseReveal|local
          class="inset-field flex items-start gap-2 px-3 py-2.5 text-[12.5px]"
          style="color: var(--text);"
        >
          <AlertCircle size={15} class="mt-0.5 shrink-0" />
          <span>{t.updateAndroidPermissionHint}</span>
        </div>
      {:else if appReleaseStore.installStatus === "installer_launched"}
        <div
          transition:collapseReveal|local
          class="inset-field flex items-start gap-2 px-3 py-2.5 text-[12.5px]"
          style="color: var(--text);"
        >
          <CheckCircle2 size={15} class="mt-0.5 shrink-0" />
          <span>{t.updateAndroidInstallerOpened}</span>
        </div>
      {/if}

      {#if appReleaseStore.installError}
        <div
          transition:collapseReveal|local
          class="inset-field flex items-start gap-2 px-3 py-2.5 text-[12.5px]"
          style="color: var(--red-text);"
        >
          <AlertCircle size={15} class="mt-0.5 shrink-0" />
          <span class="break-words">{appReleaseStore.installError}</span>
        </div>
      {/if}

      {#if !appReleaseStore.installing}
        <div class="flex flex-wrap items-center justify-end gap-2 pt-1">
          <button
            type="button"
            use:pressable
            onclick={() => appReleaseStore.dismissPrompt()}
            class="btn-secondary press-spring h-10 rounded-[12px] px-3.5 text-[12.5px]"
          >
            {t.updateLater}
          </button>

          <button
            type="button"
            use:pressable
            onclick={() => appReleaseStore.openReleasePage()}
            class="btn-secondary press-spring h-10 rounded-[12px] px-3.5 text-[12.5px]"
          >
            <ExternalLink size={13} />
            <span>{t.viewRelease}</span>
          </button>

          <button
            type="button"
            use:pressable
            onclick={() => appReleaseStore.installNow()}
            class="btn-primary press-spring h-10 rounded-[12px] px-4 text-[12.5px]"
          >
            <Download size={14} />
            <span>
              {appReleaseStore.installStatus === "permission_required"
                ? t.updateInstallNow
                : t.updateDownloadAndInstall}
            </span>
          </button>
        </div>
      {/if}
    </div>
  {/if}
</GlassSheet>
