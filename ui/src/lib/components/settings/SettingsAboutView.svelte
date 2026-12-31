<script lang="ts">
  import { ExternalLink } from "lucide-svelte";
  import { api, formatAppError } from "../../api";
  import type { FullDictionary } from "../../i18n";
  import { pressable } from "../../motion";
  import { settingsStore } from "../../stores/settings.svelte";
  import { toasts } from "../../stores/toast.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";

  interface Props {
    t: FullDictionary;
  }

  let { t }: Props = $props();

  const DEVELOPER_NAME = "DUXGVEB";
  const DEVELOPER_URL = "https://github.com/DUXGVEB";
  const INVESTOR_NAME = "Vinhfat";

  const guideSteps = $derived([
    t.aboutGuideAdd,
    t.aboutGuideMenu,
    t.aboutGuideTurn,
    t.aboutGuideZoom,
    t.aboutGuideBookmark,
  ]);

  async function openDeveloperProfile() {
    try {
      await api.openExternalUrl(DEVELOPER_URL);
    } catch (err) {
      toasts.push(formatAppError(err, settingsStore.value.language).detail, "error", 3200);
    }
  }
</script>

<div class="flex flex-col gap-5">
  <SettingGroup id="settings-developer" title={t.aboutDeveloperTitle}>
    <SettingRow label={DEVELOPER_NAME}>
      <button
        type="button"
        use:pressable
        onclick={() => void openDeveloperProfile()}
        class="btn-secondary press-spring h-9 shrink-0 rounded-[12px] px-3.5 text-[12.5px]"
      >
        <ExternalLink size={13} />
        <span>GitHub</span>
      </button>
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-investor" title={t.aboutInvestorTitle}>
    <SettingRow label={INVESTOR_NAME} />
  </SettingGroup>

  <SettingGroup id="settings-guide" title={t.aboutGuideTitle}>
    {#each guideSteps as step (step)}
      <p class="px-4 py-3 text-[13.5px] leading-relaxed" style="color: var(--text);">{step}</p>
    {/each}
    <p class="px-4 py-3 text-[13px] leading-relaxed" style="color: var(--text-muted);">
      {t.aboutGuideOutro}
    </p>
  </SettingGroup>
</div>
