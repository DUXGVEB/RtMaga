<script lang="ts">
  import {
    ChevronDown,
    ChevronRight,
    Download,
    Eye,
    EyeOff,
    Loader2,
    Monitor,
    Moon,
    RefreshCw,
    RotateCcw,
    Sun,
    Trash2,
  } from "lucide-svelte";
  import {
    AI_OFFLINE_OCR_PACKS,
    AI_PROVIDER_PRESETS,
    AI_SOURCE_LANG_OPTIONS,
    AI_TARGET_LANG_OPTIONS,
  } from "../../aiTranslateHelpers";
  import { api, formatAppError } from "../../api";
  import {
    isAiEngineBlockedByBatterySaver,
    isBatterySaverActive,
  } from "../../batterySaver";
  import type { FullDictionary } from "../../i18n";
  import { edgeHoldGestureEnabled, edgeScrollEnabled, scrollSpeed } from "../../edgeScroll";
  import { pressable, springSegmentedPill } from "../../motion";
  import { aiTranslateStore } from "../../stores/aiTranslate.svelte";
  import { toasts } from "../../stores/toast.svelte";
  import type {
    AiCapabilitiesView,
    DoubleTapAction,
    HonorificsMode,
    LocalNmtPackId,
    ModelDownloadNetwork,
    OverlayMode,
    ProviderModelInfo,
    ReaderBg,
    ReadingDirection,
    Settings,
    SettingsSection,
    SfxMode,
    TranslateTriggerMode,
    TranslationEngineKind,
    TranslationStyle,
  } from "../../types";
  import CollapsiblePanel from "../CollapsiblePanel.svelte";
  import LocalNmtPackPicker from "../LocalNmtPackPicker.svelte";
  import RangeSlider from "../RangeSlider.svelte";
  import ToggleSwitch from "../ToggleSwitch.svelte";
  import SettingAccordion from "./SettingAccordion.svelte";
  import SettingGroup from "./SettingGroup.svelte";
  import SettingRow from "./SettingRow.svelte";
  import type { SettingsPatchFn } from "./types";

  interface Props {
    settings: Settings;
    t: FullDictionary;
    resettingSection: SettingsSection | null;
    behaviorOpen?: boolean;
    onPatch: SettingsPatchFn;
    onResetSection: (section: SettingsSection) => void;
    onOpenAccessibility: () => void;
  }

  let {
    settings: s,
    t,
    resettingSection,
    behaviorOpen = $bindable(false),
    onPatch,
    onResetSection,
    onOpenAccessibility,
  }: Props = $props();

  const dimEnabled = $derived(s.reader.vertical.dimUnfocused);
  const dimLevel = $derived(s.reader.vertical.dimLevel);
  const ai = $derived(s.aiTranslation);
  const batterySaverOn = $derived(isBatterySaverActive(s.accessibility.batterySaver));
  const isCloudEngine = $derived(
    ai.engine === "gemini" || ai.engine === "groq" || ai.engine === "openrouter"
  );

  let aiTranslationOpen = $state(false);
  let aiAdvancedOpen = $state(false);
  let urlDiscoveryOpen = $state(false);
  let showApiKey = $state(false);
  let fetchingModels = $state(false);
  let liveModelsByProvider = $state<Record<string, ProviderModelInfo[]>>({});
  let aiCaps = $state<AiCapabilitiesView | null>(null);
  let busyOcrPack = $state<string | null>(null);
  let clearingAiCache = $state(false);
  let slmEndpointDraft = $state("");
  let slmBusy = $state(false);

  $effect(() => {
    if (!aiTranslationOpen) return;
    if (aiCaps === null) {
      void aiTranslateStore
        .refreshCapabilities()
        .then((caps) => {
          if (!caps) return;
          aiCaps = caps;
          slmEndpointDraft = caps.localSlmEndpoint ?? s.aiTranslation.localSlmEndpoint ?? "";
        })
        .catch(() => {});
    }
  });

  function currentCloudKey(): string {
    if (ai.engine === "gemini") return ai.geminiApiKey ?? "";
    if (ai.engine === "groq") return ai.groqApiKey ?? "";
    if (ai.engine === "openrouter") return ai.openrouterApiKey ?? "";
    return "";
  }

  function currentCloudModel(): string {
    if (ai.engine === "gemini") return ai.geminiModel;
    if (ai.engine === "groq") return ai.groqModel;
    if (ai.engine === "openrouter") return ai.openrouterModel;
    return "";
  }

  function patchCloudKey(val: string) {
    const clean = val.trim() || null;
    onPatch((d) => {
      if (d.aiTranslation.engine === "gemini") d.aiTranslation.geminiApiKey = clean;
      else if (d.aiTranslation.engine === "groq") d.aiTranslation.groqApiKey = clean;
      else if (d.aiTranslation.engine === "openrouter") d.aiTranslation.openrouterApiKey = clean;
    }, 200);
  }

  function patchCloudModel(val: string) {
    const clean = val.trim();
    onPatch((d) => {
      if (d.aiTranslation.engine === "gemini") d.aiTranslation.geminiModel = clean;
      else if (d.aiTranslation.engine === "groq") d.aiTranslation.groqModel = clean;
      else if (d.aiTranslation.engine === "openrouter") d.aiTranslation.openrouterModel = clean;
    }, 150);
  }

  const activeProviderPresets = $derived.by(() => {
    if (ai.engine === "gemini" || ai.engine === "groq" || ai.engine === "openrouter") {
      return AI_PROVIDER_PRESETS[ai.engine];
    }
    return [];
  });

  const mergedProviderModels = $derived.by(() => {
    const map = new Map<string, string>();
    for (const p of activeProviderPresets) {
      map.set(p.id, `${p.label} (${p.badge})`);
    }
    for (const m of liveModelsByProvider[ai.engine] ?? []) {
      if (!map.has(m.id)) {
        map.set(m.id, m.label || m.id);
      }
    }
    const cur = currentCloudModel();
    if (cur && !map.has(cur)) {
      map.set(cur, cur);
    }
    return Array.from(map.entries());
  });

  async function handleFetchModels() {
    if (!isCloudEngine || fetchingModels) return;
    const key = currentCloudKey().trim();
    if (!key) {
      toasts.push(t.aiMissingApiKeyHint, "error", 2800);
      return;
    }
    fetchingModels = true;
    try {
      const res = await api.fetchAiProviderModels(ai.engine, key);
      liveModelsByProvider = {
        ...liveModelsByProvider,
        [ai.engine]: res.liveModels,
      };
      if (res.keyValid) {
        toasts.push(t.aiKeyValidToast, "success", 2200);
      }
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      fetchingModels = false;
    }
  }

  function handleSelectLocalNmtPack(packId: LocalNmtPackId) {
    onPatch((d) => {
      d.aiTranslation.localNmtModel = packId;
    });
  }

  function handleDownloadNetworkChange(nextNet: ModelDownloadNetwork) {
    onPatch((d) => {
      d.aiTranslation.modelDownloadNetwork = nextNet;
    });
  }

  async function handleOcrPackAction(action: "download" | "delete", packId: string) {
    if (busyOcrPack) return;
    busyOcrPack = packId;
    try {
      const status = await api.manageLocalOcrModel(action, packId);
      aiTranslateStore.setDownloadedOcrPacks(status.downloadedPacks, status.activeOcrEngine);
      aiCaps = {
        gmsAvailable: aiCaps?.gmsAvailable ?? true,
        downloadedNmtPacks: aiTranslateStore.downloadedNmtPacks ?? [],
        downloadingNmtPackId: aiTranslateStore.downloadingNmtPackId,
        nmtDownloadPhase: aiTranslateStore.nmtDownloadPhase,
        nmtDownloadProgress: aiTranslateStore.nmtDownloadProgress,
        nmtDownloadedBytes: aiTranslateStore.nmtDownloadedBytes,
        nmtTotalBytes: aiTranslateStore.nmtTotalBytes,
        nmtDownloadError: aiTranslateStore.nmtDownloadError,
        deviceTotalRamMb: aiTranslateStore.deviceTotalRamMb,
        availableStorageMb: aiTranslateStore.availableStorageMb,
        downloadedOcrPacks: status.downloadedPacks,
        activeOcrEngine: status.activeOcrEngine,
        nerModelReady: aiCaps?.nerModelReady ?? false,
        localSlmReady: aiCaps?.localSlmReady ?? false,
        localSlmPath: aiCaps?.localSlmPath ?? null,
        localSlmEndpoint: aiCaps?.localSlmEndpoint ?? null,
      };
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      busyOcrPack = null;
    }
  }

  async function handleSaveSlmEndpoint() {
    if (slmBusy) return;
    slmBusy = true;
    try {
      const st = await api.manageLocalSlmModel("set_endpoint", slmEndpointDraft.trim() || null);
      onPatch((d) => {
        d.aiTranslation.localSlmEndpoint = st.endpoint;
      });
      aiCaps = {
        gmsAvailable: aiCaps?.gmsAvailable ?? true,
        downloadedNmtPacks: aiTranslateStore.downloadedNmtPacks ?? [],
        downloadingNmtPackId: aiTranslateStore.downloadingNmtPackId,
        nmtDownloadPhase: aiTranslateStore.nmtDownloadPhase,
        nmtDownloadProgress: aiTranslateStore.nmtDownloadProgress,
        nmtDownloadedBytes: aiTranslateStore.nmtDownloadedBytes,
        nmtTotalBytes: aiTranslateStore.nmtTotalBytes,
        nmtDownloadError: aiTranslateStore.nmtDownloadError,
        deviceTotalRamMb: aiTranslateStore.deviceTotalRamMb,
        availableStorageMb: aiTranslateStore.availableStorageMb,
        downloadedOcrPacks: aiCaps?.downloadedOcrPacks ?? [],
        activeOcrEngine: aiCaps?.activeOcrEngine ?? "mlkit",
        nerModelReady: aiCaps?.nerModelReady ?? false,
        localSlmReady: st.ready,
        localSlmPath: st.modelPath,
        localSlmEndpoint: st.endpoint,
      };
      toasts.push(st.detail, "info", 2200);
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 3200);
    } finally {
      slmBusy = false;
    }
  }

  async function handleClearAiCache() {
    if (clearingAiCache) return;
    clearingAiCache = true;
    try {
      const removed = await api.clearAiTranslationCache();
      toasts.push(t.aiCacheClearedToast(removed), "info", 2200);
    } catch (err) {
      toasts.push(formatAppError(err, s.language).detail, "error", 2800);
    } finally {
      clearingAiCache = false;
    }
  }
</script><div class="flex flex-col gap-5">
  <SettingGroup id="settings-reader" title={t.readerCatLayout}>
    {#snippet headerAction()}
      <button
        type="button"
        use:pressable
        onclick={() => onResetSection("reader")}
        disabled={resettingSection === "reader"}
        aria-label={t.resetSectionBtn}
        title={t.resetSectionBtn}
        class="setting-icon-btn press-spring"
      >
        <RotateCcw size={13} />
      </button>
    {/snippet}

    <SettingRow label={t.noGapModeLabel}>
      <ToggleSwitch
        checked={s.reader.vertical.noGapMode}
        ariaLabel={t.noGapModeLabel}
        onchange={(checked) => {
          onPatch((d) => {
            d.reader.vertical.noGapMode = checked;
            if (!checked && d.reader.vertical.pageGapPx === 0) {
              d.reader.vertical.pageGapPx = 12;
              d.reader.gapPx = 12;
            }
          });
        }}
      />
    </SettingRow>

    <CollapsiblePanel
      open={!s.reader.vertical.noGapMode}
      contentClass="border-t"
      contentStyle="border-color: var(--divider);"
    >
      <SettingRow label={t.previewGapChip} layout="row">
        <div class="flex w-[136px] items-center gap-2.5 sm:w-48">
          <RangeSlider
            min={0}
            max={48}
            step={2}
            value={s.reader.vertical.pageGapPx}
            ariaLabel={t.gapLabel(s.reader.vertical.pageGapPx)}
            onInput={(v) => {
              onPatch((d) => {
                d.reader.vertical.pageGapPx = v;
                d.reader.gapPx = v;
              }, 150);
            }}
            class="min-w-0 flex-1"
          />
          <span class="slider-val">{s.reader.vertical.pageGapPx}px</span>
        </div>
      </SettingRow>
    </CollapsiblePanel>

    <SettingRow label={t.previewMarginChip} layout="row">
      <div class="flex w-[136px] items-center gap-2.5 sm:w-48">
        <RangeSlider
          min={0}
          max={64}
          step={2}
          value={s.reader.behavior.verticalMarginPx}
          ariaLabel={t.verticalMarginLabel(s.reader.behavior.verticalMarginPx)}
          onInput={(v) => {
            onPatch((d) => (d.reader.behavior.verticalMarginPx = v), 150);
          }}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.behavior.verticalMarginPx}px</span>
      </div>
    </SettingRow>

    <SettingRow label={t.autoAppendNext}>
      <ToggleSwitch
        checked={s.reader.autoNextChapter}
        ariaLabel={t.autoAppendNext}
        onchange={(checked) => onPatch((d) => (d.reader.autoNextChapter = checked))}
      />
    </SettingRow>

    <SettingRow label={t.edgeGestureLabel}>
      <ToggleSwitch
        checked={$edgeHoldGestureEnabled}
        ariaLabel={t.edgeGestureLabel}
        onchange={(checked) => edgeHoldGestureEnabled.set(checked)}
      />
    </SettingRow>

    <SettingRow label={t.edgeScrollLabel}>
      <ToggleSwitch
        checked={$edgeScrollEnabled}
        ariaLabel={t.edgeScrollLabel}
        onchange={(checked) => edgeScrollEnabled.set(checked)}
      />
    </SettingRow>

    <SettingRow label={t.edgeScrollSpeedLabel} layout="row">
      <div class="flex w-[148px] items-center gap-2.5 sm:w-52">
        <RangeSlider
          min={20}
          max={600}
          step={10}
          value={$scrollSpeed}
          ariaLabel={t.edgeScrollSpeedLabel}
          onInput={(v) => scrollSpeed.set(v)}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{$scrollSpeed}</span>
      </div>
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-reader-display" title={t.readerCatDisplay}>
    <SettingRow label={t.readerBg} layout="row">
      <div
        use:springSegmentedPill={s.reader.readerBg}
        class="inset-field inline-grid grid-cols-3 rounded-[12px] p-1"
        role="radiogroup"
        aria-label={t.readerBg}
      >
        {#each [["dark", t.bgDark], ["light", t.bgLight], ["follow_theme", t.bgAppTheme]] as [val, label] (val)}
          {@const active = s.reader.readerBg === val}
          <button
            type="button"
            role="radio"
            aria-checked={active}
            aria-label={label}
            title={label}
            use:pressable
            onclick={() => onPatch((d) => (d.reader.readerBg = val as ReaderBg))}
            class="seg-btn seg-btn-icon press-spring"
            class:seg-btn-active={active}
          >
            {#if val === "dark"}
              <Moon size={15} aria-hidden="true" />
            {:else if val === "light"}
              <Sun size={15} aria-hidden="true" />
            {:else}
              <Monitor size={15} aria-hidden="true" />
            {/if}
          </button>
        {/each}
      </div>
    </SettingRow>

    <SettingRow label={t.autoWebtoonLabel}>
      <ToggleSwitch
        checked={s.reader.autoWebtoonDetect}
        ariaLabel={t.autoWebtoonLabel}
        onchange={(checked) => onPatch((d) => (d.reader.autoWebtoonDetect = checked))}
      />
    </SettingRow>

    <SettingRow label={t.dimUnfocusedLabel}>
      <ToggleSwitch
        checked={dimEnabled}
        ariaLabel={t.dimUnfocusedLabel}
        onchange={(checked) => onPatch((d) => (d.reader.vertical.dimUnfocused = checked))}
      />

      {#snippet below()}
        <CollapsiblePanel open={dimEnabled}>
          <div class="inset-field flex items-center gap-3 px-3 py-2">
            <RangeSlider
              min={0}
              max={100}
              step={5}
              value={dimLevel}
              ariaLabel={t.dimLevelLabel(dimLevel)}
              onInput={(v) => onPatch((d) => (d.reader.vertical.dimLevel = v), 120)}
              class="min-w-0 flex-1"
            />
            <span class="slider-val">{dimLevel}%</span>
          </div>
        </CollapsiblePanel>
      {/snippet}
    </SettingRow>
  </SettingGroup>

  <SettingGroup id="settings-reader-controls" title={t.readerCatControls}>
    <SettingRow label={t.doubleTapActionLabel} forId="reader-double-tap" layout="row">
      <select
        id="reader-double-tap"
        value={s.reader.behavior.doubleTapAction}
        onchange={(e) => {
          const action = e.currentTarget.value as DoubleTapAction;
          onPatch((d) => (d.reader.behavior.doubleTapAction = action));
        }}
        class="setting-select w-auto max-w-[165px]"
      >
        <option value="zoom">{t.doubleTapZoom}</option>
        <option value="toggle_toolbar">{t.doubleTapToggleToolbar}</option>
        <option value="next_page">{t.doubleTapNextPage}</option>
        <option value="disabled">{t.doubleTapDisabled}</option>
      </select>
    </SettingRow>
  </SettingGroup>

  <SettingAccordion
    id="settings-reader-behavior"
    title={t.readerCatBehavior}
    flush={true}
    bind:open={behaviorOpen}
  >
    <SettingRow label={t.keepScreenOnLabel}>
      <ToggleSwitch
        checked={s.reader.behavior.keepScreenOn}
        ariaLabel={t.keepScreenOnLabel}
        onchange={(checked) => onPatch((d) => (d.reader.behavior.keepScreenOn = checked))}
      />
    </SettingRow>

    <SettingRow label={t.autoMarkReadLabel}>
      <ToggleSwitch
        checked={s.reader.behavior.autoMarkReadOnOpen}
        ariaLabel={t.autoMarkReadLabel}
        onchange={(checked) => onPatch((d) => (d.reader.behavior.autoMarkReadOnOpen = checked))}
      />
    </SettingRow>

    <SettingRow label={t.skipBrokenImagesLabel}>
      <ToggleSwitch
        checked={s.reader.behavior.skipBrokenImages}
        ariaLabel={t.skipBrokenImagesLabel}
        onchange={(checked) => onPatch((d) => (d.reader.behavior.skipBrokenImages = checked))}
      />
    </SettingRow>

    <SettingRow label={t.navigationSpeedLabel(s.reader.behavior.navigationSpeed)} layout="row">
      <div class="flex w-[128px] items-center gap-2.5 sm:w-48">
        <RangeSlider
          min={1}
          max={10}
          step={1}
          value={s.reader.behavior.navigationSpeed}
          ariaLabel={t.navigationSpeedLabel(s.reader.behavior.navigationSpeed)}
          onInput={(v) => {
            const clamped = Math.max(1, Math.min(10, Math.round(v)));
            onPatch((d) => (d.reader.behavior.navigationSpeed = clamped), 100);
          }}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.behavior.navigationSpeed}</span>
      </div>
    </SettingRow>

    <SettingRow label={t.preloadLabel(s.reader.preloadImages)} layout="row">
      <div class="flex w-[128px] items-center gap-2.5 sm:w-48">
        <RangeSlider
          min={5}
          max={8}
          step={1}
          value={s.reader.preloadImages}
          ariaLabel={t.preloadLabel(s.reader.preloadImages)}
          onInput={(v) => onPatch((d) => (d.reader.preloadImages = v), 150)}
          class="min-w-0 flex-1"
        />
        <span class="slider-val">{s.reader.preloadImages}</span>
      </div>
    </SettingRow>

    <button
      type="button"
      use:pressable
      onclick={onOpenAccessibility}
      class="press-spring press-row flex w-full items-center justify-between gap-3 px-4 py-3.5 text-left"
    >
      <span class="truncate text-[14px] font-semibold" style="color: var(--text);">
        {t.settingsTabAccessibility}
      </span>
      <ChevronRight size={15} style="color: var(--text-muted);" />
    </button>
  </SettingAccordion>

  <SettingAccordion
    id="settings-ai-translation"
    title={t.aiTranslateTitle}
    flush={true}
    bind:open={aiTranslationOpen}
  >
    <SettingRow label={t.aiTranslateEngineLabel} forId="ai-engine-select" layout="row">
      <select
        id="ai-engine-select"
        value={ai.engine}
        onchange={(e) => {
          const val = e.currentTarget.value as TranslationEngineKind;
          if (batterySaverOn && isAiEngineBlockedByBatterySaver(val)) return;
          onPatch((d) => (d.aiTranslation.engine = val));
        }}
        class="setting-select w-auto max-w-[205px]"
      >
        <option value="google_translate" disabled={batterySaverOn}>{t.aiEngineGoogle}</option>
        <option value="local_nmt">{t.aiEngineLocalNmt}</option>
        <option value="local_slm" disabled={batterySaverOn}>{t.aiEngineLocalSlm}</option>
        <option value="gemini" disabled={batterySaverOn}>{t.aiEngineGemini}</option>
        <option value="groq" disabled={batterySaverOn}>{t.aiEngineGroq}</option>
        <option value="openrouter" disabled={batterySaverOn}>{t.aiEngineOpenRouter}</option>
      </select>
      {#snippet below()}
        {#if batterySaverOn}
          <p class="text-[11.5px] leading-snug" style="color: var(--text-muted);">
            {t.a11yBatterySaverAiLockedHint}
          </p>
        {/if}
      {/snippet}
    </SettingRow>

    <SettingRow label={t.aiSourceLangLabel} forId="ai-src-lang" layout="row">
      <select
        id="ai-src-lang"
        value={ai.sourceLang}
        onchange={(e) => {
          const val = e.currentTarget.value;
          onPatch((d) => (d.aiTranslation.sourceLang = val));
        }}
        class="setting-select w-auto max-w-[175px]"
      >
        {#each AI_SOURCE_LANG_OPTIONS as opt (opt.code)}
          <option value={opt.code}>{opt.code === "auto" ? t.aiLangAuto : opt.label}</option>
        {/each}
      </select>
    </SettingRow>

    <SettingRow label={t.aiTargetLangLabel} forId="ai-dst-lang" layout="row">
      <select
        id="ai-dst-lang"
        value={ai.targetLang}
        onchange={(e) => {
          const val = e.currentTarget.value;
          onPatch((d) => (d.aiTranslation.targetLang = val));
        }}
        class="setting-select w-auto max-w-[175px]"
      >
        <option value="">{t.aiTargetFollowApp} ({s.language})</option>
        {#each AI_TARGET_LANG_OPTIONS as opt (opt.code)}
          <option value={opt.code}>{opt.label}</option>
        {/each}
      </select>
    </SettingRow>

    {#if ai.engine === "local_nmt"}
      <div class="flex flex-col gap-2.5 border-t px-4 py-3" style="border-color: var(--divider);">
        <LocalNmtPackPicker
          selectedModel={ai.localNmtModel}
          downloadNetwork={ai.modelDownloadNetwork}
          language={s.language}
          {t}
          onSelectModel={handleSelectLocalNmtPack}
          onChangeNetwork={handleDownloadNetworkChange}
        />
      </div>
    {:else if ai.engine === "local_slm"}
      <div class="flex items-center gap-2 border-t px-4 py-3" style="border-color: var(--divider);">
        <input
          type="url"
          bind:value={slmEndpointDraft}
          placeholder="http://127.0.0.1:8080/v1/chat/completions"
          aria-label={t.aiLocalSlmEndpointLabel}
          class="setting-select min-w-0 flex-1 text-[12px]"
        />
        <button
          type="button"
          use:pressable
          disabled={slmBusy}
          onclick={() => void handleSaveSlmEndpoint()}
          class="setting-btn press-spring shrink-0"
        >
          {t.aiLocalSlmSaveBtn}
        </button>
      </div>
    {:else if isCloudEngine}
      <div class="flex flex-col gap-2.5 border-t px-4 py-3" style="border-color: var(--divider);">
        <div class="flex flex-col gap-1.5">
          <label for="ai-api-key" class="text-[12px] font-semibold" style="color: var(--text-muted);">
            {t.aiApiKeyLabel}
          </label>
          <div class="flex items-center gap-1.5">
            <input
              id="ai-api-key"
              type={showApiKey ? "text" : "password"}
              value={currentCloudKey()}
              oninput={(e) => patchCloudKey(e.currentTarget.value)}
              placeholder={t.aiApiKeyPlaceholder}
              autocomplete="off"
              autocapitalize="off"
              spellcheck={false}
              class="setting-select min-w-0 flex-1"
            />
            <button
              type="button"
              use:pressable
              onclick={() => {
                showApiKey = !showApiKey;
              }}
              aria-label={t.aiApiKeyLabel}
              class="setting-icon-btn press-spring"
            >
              {#if showApiKey}
                <EyeOff size={14} />
              {:else}
                <Eye size={14} />
              {/if}
            </button>
          </div>
        </div>

        <div class="flex flex-col gap-1.5">
          <label for="ai-model-preset" class="text-[12px] font-semibold" style="color: var(--text-muted);">
            {t.aiModelPresetLabel}
          </label>
          <select
            id="ai-model-preset"
            value={currentCloudModel()}
            onchange={(e) => patchCloudModel(e.currentTarget.value)}
            class="setting-select w-full"
          >
            {#each mergedProviderModels as [id, label] (id)}
              <option value={id}>{label}</option>
            {/each}
          </select>
        </div>

        <div class="flex items-center gap-2">
          <input
            type="text"
            value={currentCloudModel()}
            oninput={(e) => patchCloudModel(e.currentTarget.value)}
            placeholder={t.aiCustomModelLabel}
            aria-label={t.aiCustomModelLabel}
            class="setting-select min-w-0 flex-1"
          />
          <button
            type="button"
            use:pressable
            disabled={fetchingModels || !currentCloudKey().trim()}
            onclick={() => void handleFetchModels()}
            class="setting-btn press-spring shrink-0"
          >
            {#if fetchingModels}
              <Loader2 size={13} class="animate-spin" />
            {:else}
              <RefreshCw size={13} />
            {/if}
            <span>{t.aiFetchModelsBtn}</span>
          </button>
        </div>
      </div>
    {/if}

    <button
      type="button"
      use:pressable
      onclick={() => {
        aiAdvancedOpen = !aiAdvancedOpen;
      }}
      aria-expanded={aiAdvancedOpen}
      class="press-spring press-row flex w-full items-center justify-between gap-3 border-t px-4 py-3 text-left"
      style="border-color: var(--divider);"
    >
      <span class="truncate text-[13px] font-semibold" style="color: var(--text-muted);">
        {t.aiAdvancedOptions}
      </span>
      <ChevronDown
        size={15}
        aria-hidden="true"
        class="chevron-rot shrink-0"
        data-open={aiAdvancedOpen ? "true" : "false"}
        style="color: var(--text-muted);"
      />
    </button>

    <CollapsiblePanel
      open={aiAdvancedOpen}
      contentClass="border-t accordion-rows"
      contentStyle="border-color: var(--divider);"
    >
      <SettingRow label={t.aiDirectionLabel} forId="ai-direction" layout="row">
        <select
          id="ai-direction"
          value={ai.readingDirection}
          onchange={(e) => {
            const val = e.currentTarget.value as ReadingDirection;
            onPatch((d) => (d.aiTranslation.readingDirection = val));
          }}
          class="setting-select w-auto max-w-[175px]"
        >
          <option value="auto">{t.aiDirectionAuto}</option>
          <option value="rtl">{t.aiDirectionRtl}</option>
          <option value="ltr">{t.aiDirectionLtr}</option>
        </select>
      </SettingRow>

      <SettingRow label={t.aiStyleLabel} forId="ai-style" layout="row">
        <select
          id="ai-style"
          value={ai.translationStyle}
          onchange={(e) => {
            const val = e.currentTarget.value as TranslationStyle;
            onPatch((d) => (d.aiTranslation.translationStyle = val));
          }}
          class="setting-select w-auto max-w-[165px]"
        >
          <option value="natural">{t.aiStyleNatural}</option>
          <option value="literal">{t.aiStyleLiteral}</option>
          <option value="casual">{t.aiStyleCasual}</option>
        </select>
      </SettingRow>

      <SettingRow label={t.aiHonorificsLabel} forId="ai-honorifics" layout="row">
        <select
          id="ai-honorifics"
          value={ai.honorificsMode}
          onchange={(e) => {
            const val = e.currentTarget.value as HonorificsMode;
            onPatch((d) => (d.aiTranslation.honorificsMode = val));
          }}
          class="setting-select w-auto max-w-[165px]"
        >
          <option value="keep">{t.aiHonorificsKeep}</option>
          <option value="adapt">{t.aiHonorificsAdapt}</option>
        </select>
      </SettingRow>

      <SettingRow label={t.aiSfxModeLabel} forId="ai-sfx" layout="row">
        <select
          id="ai-sfx"
          value={ai.sfxMode}
          onchange={(e) => {
            const val = e.currentTarget.value as SfxMode;
            onPatch((d) => (d.aiTranslation.sfxMode = val));
          }}
          class="setting-select w-auto max-w-[165px]"
        >
          <option value="skip">{t.aiSfxSkip}</option>
          <option value="translate">{t.aiSfxTranslate}</option>
        </select>
      </SettingRow>

      <SettingRow label={t.aiOverlayModeLabel} forId="ai-overlay" layout="row">
        <select
          id="ai-overlay"
          value={ai.overlayMode}
          onchange={(e) => {
            const val = e.currentTarget.value as OverlayMode;
            onPatch((d) => (d.aiTranslation.overlayMode = val));
          }}
          class="setting-select w-auto max-w-[175px]"
        >
          <option value="replace">{t.aiOverlayReplace}</option>
          <option value="peek_bilingual">{t.aiOverlayPeek}</option>
          <option value="original">{t.aiOverlayOriginal}</option>
        </select>
      </SettingRow>

      <SettingRow label={t.aiTriggerModeLabel} forId="ai-trigger" layout="row">
        <select
          id="ai-trigger"
          value={ai.triggerMode}
          onchange={(e) => {
            const val = e.currentTarget.value as TranslateTriggerMode;
            onPatch((d) => (d.aiTranslation.triggerMode = val));
          }}
          class="setting-select w-auto max-w-[175px]"
        >
          <option value="manual_page">{t.aiTriggerManual}</option>
          <option value="auto_chapter">{t.aiTriggerAuto}</option>
        </select>
      </SettingRow>

      <SettingRow label={t.aiUseChapterContext}>
        <ToggleSwitch
          checked={ai.useChapterContext}
          ariaLabel={t.aiUseChapterContext}
          onchange={(checked) => onPatch((d) => (d.aiTranslation.useChapterContext = checked))}
        />
      </SettingRow>

      {#if ai.engine !== "google_translate"}
        <SettingRow label={t.aiAutoFallbackLabel}>
          <ToggleSwitch
            checked={ai.autoFallbackToGoogle}
            ariaLabel={t.aiAutoFallbackLabel}
            onchange={(checked) => onPatch((d) => (d.aiTranslation.autoFallbackToGoogle = checked))}
          />
        </SettingRow>
      {/if}

      <SettingRow label={t.aiFontScaleLabel(ai.fontScalePercent)} layout="row">
        <div class="flex w-[128px] items-center gap-2.5 sm:w-48">
          <RangeSlider
            min={80}
            max={130}
            step={5}
            value={ai.fontScalePercent}
            ariaLabel={t.aiFontScaleLabel(ai.fontScalePercent)}
            onInput={(v) => onPatch((d) => (d.aiTranslation.fontScalePercent = v), 120)}
            class="min-w-0 flex-1"
          />
          <span class="slider-val">{ai.fontScalePercent}%</span>
        </div>
      </SettingRow>

      <SettingRow label={t.aiMaskOpacityLabel(ai.maskOpacityPercent)} layout="row">
        <div class="flex w-[128px] items-center gap-2.5 sm:w-48">
          <RangeSlider
            min={75}
            max={100}
            step={5}
            value={ai.maskOpacityPercent}
            ariaLabel={t.aiMaskOpacityLabel(ai.maskOpacityPercent)}
            onInput={(v) => onPatch((d) => (d.aiTranslation.maskOpacityPercent = v), 120)}
            class="min-w-0 flex-1"
          />
          <span class="slider-val">{ai.maskOpacityPercent}%</span>
        </div>
      </SettingRow>

      <div class="flex flex-col gap-2.5 border-t px-4 py-3" style="border-color: var(--divider);">
        <div class="flex items-center justify-between gap-2">
          <div class="text-[13px] font-bold" style="color: var(--text);">
            {t.aiOcrPacksTitle}
          </div>
          <span
            class="rounded-full px-2 py-0.5 text-[11px] font-semibold"
            style="background: var(--surface-alt); color: var(--accent);"
          >
            {t.aiOcrActiveBadge(aiCaps?.activeOcrEngine ?? "mlkit")}
          </span>
        </div>
        <div class="text-[11.5px]" style="color: var(--text-muted);">
          {t.aiOcrPacksHint}
        </div>
        <div class="flex flex-wrap gap-1.5">
          {#each AI_OFFLINE_OCR_PACKS as pack (pack.code)}
            {@const installed = (aiCaps?.downloadedOcrPacks ?? []).includes(pack.code)}
            <button
              type="button"
              use:pressable
              disabled={busyOcrPack !== null}
              onclick={() => void handleOcrPackAction(installed ? "delete" : "download", pack.code)}
              class="setting-btn press-spring"
            >
              {#if busyOcrPack === pack.code}
                <Loader2 size={12} class="animate-spin" />
              {:else if installed}
                <Trash2 size={12} />
              {:else}
                <Download size={12} />
              {/if}
              <span>{pack.label}</span>
              <span style="color: var(--text-muted);">
                {installed ? t.aiDeletePackBtn : t.aiDownloadPackBtn}
              </span>
            </button>
          {/each}
        </div>
      </div>

      {#if isCloudEngine}
        <div class="border-t px-4 py-3" style="border-color: var(--divider);">
          <input
            type="url"
            value={ai.debugApiBaseOverride ?? ""}
            oninput={(e) => {
              const v = e.currentTarget.value.trim() || null;
              onPatch((d) => (d.aiTranslation.debugApiBaseOverride = v), 200);
            }}
            placeholder="API Base Override (debug only)"
            aria-label="API Base Override"
            class="setting-select w-full text-[12px]"
          />
        </div>
      {/if}

      <div class="border-t px-4 py-3" style="border-color: var(--divider);">
        <button
          type="button"
          use:pressable
          disabled={clearingAiCache}
          onclick={() => void handleClearAiCache()}
          class="setting-btn press-spring"
        >
          <Trash2 size={13} />
          <span>{t.aiClearCacheBtn}</span>
        </button>
      </div>
    </CollapsiblePanel>
  </SettingAccordion>

  <SettingAccordion
    id="settings-url-discovery"
    title={t.urlDiscoverySectionTitle}
    flush={true}
    bind:open={urlDiscoveryOpen}
  >
    <SettingRow label={t.urlDiscoveryDefaultNonCanvas}>
      <ToggleSwitch
        checked={s.urlDiscovery.defaultNonCanvasOnly}
        ariaLabel={t.urlDiscoveryDefaultNonCanvas}
        onchange={(checked) => onPatch((d) => (d.urlDiscovery.defaultNonCanvasOnly = checked))}
      />
    </SettingRow>

    <div class="flex flex-col gap-2 border-t px-4 py-3" style="border-color: var(--divider);">
      <input
        type="url"
        value={s.urlDiscovery.customSearchEndpoint ?? ""}
        oninput={(e) => {
          const val = e.currentTarget.value.trim() || null;
          onPatch((d) => (d.urlDiscovery.customSearchEndpoint = val), 200);
        }}
        placeholder={t.urlDiscoveryCustomEndpoint}
        aria-label={t.urlDiscoveryCustomEndpoint}
        class="setting-select w-full text-[12px]"
      />
      <input
        type="password"
        value={s.urlDiscovery.customSearchApiKey ?? ""}
        oninput={(e) => {
          const val = e.currentTarget.value.trim() || null;
          onPatch((d) => (d.urlDiscovery.customSearchApiKey = val), 200);
        }}
        placeholder={t.urlDiscoveryCustomKey}
        aria-label={t.urlDiscoveryCustomKey}
        class="setting-select w-full text-[12px]"
      />
    </div>
  </SettingAccordion>
</div>
<style>
  .seg-btn {
    display: inline-flex;
    min-height: 34px;
    align-items: center;
    justify-content: center;
    padding: 4px 10px;
    border: none;
    border-radius: 9px;
    background: transparent;
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .seg-btn-icon {
    width: 36px;
    min-height: 32px;
    padding: 0;
  }

  .seg-btn-active {
    color: var(--primary-fg);
  }

  .setting-select {
    min-height: 40px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background-color: var(--surface-inset);
    color: var(--text);
    padding: 6px 12px;
    font-size: 13px;
    font-weight: 500;
    outline: none;
  }

  .setting-select:focus {
    border-color: var(--text);
  }

  .slider-val {
    min-width: 40px;
    text-align: right;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .setting-btn {
    display: inline-flex;
    min-height: 32px;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--chip-bg);
    color: var(--text);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .setting-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .setting-icon-btn {
    display: inline-flex;
    width: 34px;
    height: 34px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    border: 1px solid var(--border);
    background-color: var(--chip-bg);
    color: var(--text);
    cursor: pointer;
  }

  .setting-icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
