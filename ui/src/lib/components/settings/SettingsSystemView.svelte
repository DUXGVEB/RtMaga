<script lang="ts">
  import { Download, RefreshCw, RotateCcw } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { viewReveal } from "../../motion";
  import { appReleaseStore } from "../../stores/appRelease.svelte";
  import DiagnosticsPanel from "../DiagnosticsPanel.svelte";
  import FeedbackComposer from "../FeedbackComposer.svelte";
  import SettingAccordion from "./SettingAccordion.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";

  interface Props {
    t: FullDictionary;
    feedbackOpen?: boolean;
    diagnosticsOpen?: boolean;
    onRequestResetAll: () => void;
  }

  let {
    t,
    feedbackOpen = $bindable(false),
    diagnosticsOpen = $bindable(false),
    onRequestResetAll,
  }: Props = $props();
</script>

<div in:viewReveal|local={{ duration: 165, y: 6 }} class="flex flex-col gap-5">
  <!-- Version / About Summary -->
  <SettingGroup id="settings-about" title={t.appUpdatesSection}>
    <div class="px-4 py-3.5">
      <div class="flex min-h-[28px] flex-nowrap items-center gap-2">
        <span class="min-w-0 truncate whitespace-nowrap text-sm leading-snug font-medium" style="color: var(--text);">
          RtMaga v{appReleaseStore.currentVersion}
        </span>
        <button
          type="button"
          onclick={() => appReleaseStore.checkNow()}
          disabled={appReleaseStore.checking}
          class="setting-btn shrink-0 whitespace-nowrap"
        >
          <RefreshCw
            size={12}
            aria-hidden="true"
            class={appReleaseStore.checking ? "animate-spin" : ""}
          />
          <span>{t.checkReleaseNow}</span>
        </button>
        {#if appReleaseStore.release?.updateAvailable}
          <button
            type="button"
            onclick={() => appReleaseStore.openPrompt()}
            class="gpu-press inline-flex min-h-[34px] shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 py-1.5 text-xs font-semibold"
            style="background-color: var(--accent); color: var(--accent-fg);"
          >
            <Download size={12} aria-hidden="true" />
            <span>v{appReleaseStore.release.latestVersion}</span>
          </button>
        {/if}
      </div>
      <p class="mt-0.5 text-xs leading-snug" style="color: var(--text-muted);">
        {appReleaseStore.release?.updateAvailable
          ? t.releaseAvailableBanner(appReleaseStore.release.latestVersion)
          : t.settingsUpToDateShort}
      </p>
    </div>
  </SettingGroup>

  <!-- Progressive Disclosure: Feedback Composer -->
  <SettingAccordion
    id="settings-feedback"
    title={t.feedbackSectionTitle}
    bind:open={feedbackOpen}
  >
    <FeedbackComposer />
  </SettingAccordion>

  <!-- Progressive Disclosure: Diagnostics -->
  <SettingAccordion
    id="settings-diagnostics"
    title={t.diagnosticsSection}
    bind:open={diagnosticsOpen}
  >
    <DiagnosticsPanel />
  </SettingAccordion>

  <!-- Reset All -->
  <SettingGroup id="settings-reset-all">
    <SettingRow
      label={t.resetAllSection}
      danger={true}
      layout="responsive"
    >
      <button
        type="button"
        onclick={onRequestResetAll}
        class="gpu-press inline-flex min-h-[36px] shrink-0 items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-semibold"
        style="border-color: var(--danger); color: var(--danger);"
      >
        <RotateCcw size={13} aria-hidden="true" />
        <span>{t.resetAllBtn}</span>
      </button>
    </SettingRow>
  </SettingGroup>
</div>

<style>
  .setting-btn {
    display: inline-flex;
    min-height: 2.1rem;
    align-items: center;
    gap: 0.35rem;
    padding: 0.35rem 0.7rem;
    border-radius: 0.65rem;
    border: 1px solid var(--border);
    background-color: var(--surface-subtle);
    color: var(--text);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
