<script lang="ts">
  import { Download, ExternalLink, RefreshCw, RotateCcw } from "lucide-svelte";
  import { api } from "../../api";
  import type { FullDictionary } from "../../i18n";
  import { pressable } from "../../motion";
  import { appReleaseStore } from "../../stores/appRelease.svelte";
  import { toasts } from "../../stores/toast.svelte";
  import DiagnosticsPanel from "../DiagnosticsPanel.svelte";
  import FeedbackComposer from "../FeedbackComposer.svelte";
  import SettingAccordion from "./SettingAccordion.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";

  const LICENSE_ID = "AGPL-3.0-only";
  const LICENSE_URL = "https://github.com/DUXGVEB/RtMaga/blob/main/LICENSE";
  const ATTRIBUTION_LINE = "Based on RtMaga by DUXGVEB - https://github.com/DUXGVEB/RtMaga";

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

  async function openLicense() {
    try {
      await api.openExternalUrl(LICENSE_URL);
    } catch {
      toasts.push(t.aboutLicenseOpenFailed, "error", 3200);
    }
  }
</script><div class="flex flex-col gap-5">
  <SettingGroup id="settings-about" title={t.appUpdatesSection}>
    <div class="px-4 py-3.5">
      <div class="one-handed-inline-row flex min-h-[28px] flex-nowrap items-center gap-2">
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
    <div class="flex flex-col gap-2 px-4 py-3.5 text-[12.5px] leading-relaxed">
      <div class="one-handed-inline-row flex min-h-[28px] flex-wrap items-center justify-between gap-2">
        <span class="font-semibold" style="color: var(--text);">
          {t.aboutLicenseLabel}: {LICENSE_ID}
        </span>
        <a
          href={LICENSE_URL}
          target="_blank"
          rel="noopener noreferrer"
          use:pressable
          onclick={(event) => {
            event.preventDefault();
            void openLicense();
          }}
          class="btn-secondary press-spring h-8 shrink-0 rounded-[10px] px-3 text-[12px] no-underline"
        >
          <ExternalLink size={12} />
          <span>{t.aboutViewLicense}</span>
        </a>
      </div>
      <p style="color: var(--text);">{t.aboutCopyright}</p>
      <p style="color: var(--text-muted);">{t.aboutNoWarranty}</p>
      <p class="break-words" style="color: var(--text-muted);">{ATTRIBUTION_LINE}</p>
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
    <SettingRow label={t.resetAllSection} danger={true} layout="row">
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
