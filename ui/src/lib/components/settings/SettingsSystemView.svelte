<script lang="ts">
  import { Download, RefreshCw, RotateCcw } from "lucide-svelte";
  import type { FullDictionary } from "../../i18n";
  import { pressable, viewReveal } from "../../motion";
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
  <SettingGroup id="settings-about" title={t.appUpdatesSection}>
    <div class="px-4 py-3.5">
      <div class="flex min-h-[28px] flex-nowrap items-center gap-2">
        <span class="min-w-0 flex-1 truncate text-[14px] font-semibold" style="color: var(--text);">
          RtMaga v{appReleaseStore.currentVersion}
        </span>
        <button
          type="button"
          use:pressable
          onclick={() => appReleaseStore.checkNow()}
          disabled={appReleaseStore.checking}
          class="btn-secondary press-spring h-8 shrink-0 rounded-[10px] px-3 text-[12px]"
        >
          <RefreshCw size={12} class={appReleaseStore.checking ? "animate-spin" : ""} />
          <span>{t.checkReleaseNow}</span>
        </button>
        {#if appReleaseStore.release?.updateAvailable}
          <button
            type="button"
            use:pressable
            onclick={() => appReleaseStore.openPrompt()}
            class="btn-primary press-spring h-8 shrink-0 rounded-[10px] px-3 text-[12px]"
          >
            <Download size={12} />
            <span>v{appReleaseStore.release.latestVersion}</span>
          </button>
        {/if}
      </div>
    </div>
  </SettingGroup>

  <SettingAccordion id="settings-feedback" title={t.feedbackSectionTitle} bind:open={feedbackOpen}>
    <FeedbackComposer />
  </SettingAccordion>

  <SettingAccordion
    id="settings-diagnostics"
    title={t.diagnosticsSection}
    bind:open={diagnosticsOpen}
  >
    <DiagnosticsPanel />
  </SettingAccordion>

  <SettingGroup id="settings-reset-all">
    <SettingRow label={t.resetAllSection} danger={true} layout="responsive">
      <button
        type="button"
        use:pressable
        onclick={onRequestResetAll}
        class="btn-destructive-text press-spring h-9 shrink-0 rounded-[12px] px-3.5 text-[12.5px]"
      >
        <RotateCcw size={13} />
        <span>{t.resetAllBtn}</span>
      </button>
    </SettingRow>
  </SettingGroup>
</div>
