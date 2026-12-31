<script lang="ts">
  import { Check, ChevronDown, Filter, RotateCcw, Search, X } from "lucide-svelte";
  import { badgePop, quickCollapseReveal } from "../motion";
  import { settingsStore } from "../stores/settings.svelte";
  import {
    cloneFilterQuery,
    countActiveFilters,
    cycleFilterTag,
    emptyFilterQuery,
    filterQuerySignature,
    getTagFilterState,
    normalizeFilterQuery,
    removeFilterTag,
    setAxisFilterValue,
  } from "../stores/webFilter.svelte";
  import type {
    CatalogFilterQuery,
    FilterAxis,
    FilterTagOption,
    SiteFilterSchema,
    UpdatedWithinFilter,
  } from "../types";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    schema,
    value,
    loadingSchema = false,
    applying = false,
    defaultExpanded = true,
    siteLabel = "",
    onApply,
    onReset,
    onClose,
  }: {
    schema: SiteFilterSchema;
    value: CatalogFilterQuery;
    loadingSchema?: boolean;
    applying?: boolean;
    defaultExpanded?: boolean;
    siteLabel?: string;
    onApply: (next: CatalogFilterQuery) => void;
    onReset?: () => void;
    onClose?: () => void;
  } = $props();

  let expanded = $state(false);
  let expandedInitialized = false;
  let prevDefaultExpanded = false;
  let draft = $state<CatalogFilterQuery>(emptyFilterQuery());
  let lastSyncedSig = "";
  let tagSearch = $state("");
  let showAllTags = $state(false);
  let customMinCh = $state("");

  const t = $derived(settingsStore.t);

  $effect(() => {
    const nextDefault = defaultExpanded;
    if (!expandedInitialized) {
      expanded = nextDefault;
      expandedInitialized = true;
      prevDefaultExpanded = nextDefault;
      return;
    }
    if (nextDefault && !prevDefaultExpanded) {
      expanded = true;
    }
    prevDefaultExpanded = nextDefault;
  });

  $effect(() => {
    const nextSig = filterQuerySignature(value);
    if (nextSig !== lastSyncedSig) {
      lastSyncedSig = nextSig;
      draft = cloneFilterQuery(value);
      customMinCh = value.minChapters && value.minChapters > 0 ? String(value.minChapters) : "";
    }
  });

  const activeCount = $derived(countActiveFilters(draft, schema));
  const appliedCount = $derived(countActiveFilters(value, schema));
  const locked = $derived(applying || loadingSchema);

  const tagLabelById = $derived.by(() => {
    const map = new Map<string, string>();
    for (const tag of schema.tags ?? []) {
      map.set(tag.id.trim().toLowerCase(), tag.label);
    }
    return map;
  });

  const activeTagPills = $derived.by(() => {
    const pills: { id: string; label: string; mode: "include" | "exclude" }[] = [];
    for (const id of draft.includeTags) {
      pills.push({
        id,
        label: tagLabelById.get(id.trim().toLowerCase()) ?? id,
        mode: "include",
      });
    }
    for (const id of draft.excludeTags) {
      pills.push({
        id,
        label: tagLabelById.get(id.trim().toLowerCase()) ?? id,
        mode: "exclude",
      });
    }
    return pills;
  });

  const filteredTags = $derived.by((): FilterTagOption[] => {
    const q = tagSearch.trim().toLowerCase();
    const list = schema.tags ?? [];
    if (!q) return list;
    return list.filter(
      (tag) => tag.label.toLowerCase().includes(q) || tag.id.toLowerCase().includes(q)
    );
  });

  const visibleTags = $derived.by((): FilterTagOption[] => {
    const list = filteredTags;
    if (showAllTags || tagSearch.trim().length > 0) return list;
    const head = list.slice(0, 24);
    const headIds = new Set(head.map((tag) => tag.id.trim().toLowerCase()));
    const extraActive = list.filter(
      (tag) => !headIds.has(tag.id.trim().toLowerCase()) && getTagFilterState(draft, tag.id) !== "off"
    );
    return extraActive.length > 0 ? [...head, ...extraActive] : head;
  });

  const hiddenTagCount = $derived(Math.max(0, filteredTags.length - visibleTags.length));

  function tagState(tagId: string): "off" | "include" | "exclude" {
    return getTagFilterState(draft, tagId);
  }

  function toggleExpanded() {
    if (applying) return;
    if (loadingSchema) return;
    expanded = !expanded;
  }

  function cycleTag(tagId: string) {
    if (applying) return;
    if (loadingSchema) return;
    draft = cycleFilterTag(draft, tagId);
  }

  function clearTag(tagId: string) {
    if (applying) return;
    if (loadingSchema) return;
    draft = removeFilterTag(draft, tagId);
  }

  function setMinChaptersPreset(val: number | null) {
    if (applying) return;
    if (loadingSchema) return;
    draft = { ...draft, minChapters: val };
    customMinCh = val ? String(val) : "";
  }

  function setUpdatedWithin(val: UpdatedWithinFilter) {
    if (applying) return;
    if (loadingSchema) return;
    draft = { ...draft, updatedWithin: val };
  }

  function setAxisValue(axis: FilterAxis, val: string) {
    if (applying) return;
    if (loadingSchema) return;
    draft = setAxisFilterValue(draft, axis, axis.key, val);
  }

  function handleApply() {
    if (applying) return;
    if (loadingSchema) return;
    const parsedCustom = Number.parseInt(customMinCh.trim(), 10);
    const minCh = Number.isFinite(parsedCustom) && parsedCustom > 0 ? parsedCustom : null;
    const finalized = normalizeFilterQuery({
      ...cloneFilterQuery(draft),
      minChapters: minCh,
    });
    draft = finalized;
    lastSyncedSig = filterQuerySignature(finalized);
    onApply(finalized);
  }

  function handleReset() {
    if (applying) return;
    if (loadingSchema) return;
    const empty = emptyFilterQuery();
    draft = empty;
    lastSyncedSig = filterQuerySignature(empty);
    customMinCh = "";
    tagSearch = "";
    if (onReset) {
      onReset();
    } else {
      onApply(empty);
    }
  }

  const minChapterPresets = [null, 10, 20, 50, 100, 200] as const;
</script><section
  aria-busy={locked}
  class="card-surface flex flex-col gap-3 rounded-2xl p-3.5 sm:p-4"
>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <button
      type="button"
      disabled={locked}
      onclick={toggleExpanded}
      aria-expanded={expanded}
      class="gpu-press inline-flex items-center gap-2 text-left text-xs font-semibold disabled:pointer-events-none disabled:opacity-55 sm:text-sm"
      style="color: var(--text);"
    >
      <Filter size={15} style="color: var(--accent);" />
      <span>
        {t.webFilterTitle}
        {#if siteLabel}
          <span class="font-normal opacity-75">· {siteLabel}</span>
        {/if}
      </span>
      {#if activeCount > 0}
        <span
          transition:badgePop|local
          class="rounded-full px-2 py-0.5 text-[11px] font-semibold"
          style="background-color: var(--accent-soft); color: var(--accent);"
        >
          {t.webFilterActiveCount(activeCount)}
        </span>
      {/if}
      {#if loadingSchema}
        <LatticeLoader size="xs" inline />
      {/if}
      <ChevronDown
        size={15}
        class="chevron-rot opacity-65"
        style="transition-duration: 140ms;"
        data-open={expanded ? "true" : "false"}
      />
    </button>

    <div class="flex items-center gap-1.5">
      {#if activeCount > 0 || appliedCount > 0}
        <span transition:badgePop|local class="inline-flex">
          <button
            type="button"
            onclick={handleReset}
            disabled={locked}
            class="gpu-press inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 text-xs font-medium disabled:opacity-45"
            style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text-muted);"
          >
            <RotateCcw size={12} />
            <span>{t.webFilterResetBtn}</span>
          </button>
        </span>
      {/if}
      <button
        type="button"
        onclick={handleApply}
        disabled={locked}
        class="btn-primary gpu-press h-8 rounded-[10px] px-3 text-[12px] disabled:opacity-45"
      >
        {#if applying}
          <LatticeLoader size="xs" tone="inherit" inline />
        {/if}
        <span>{t.webFilterApplyBtn}</span>
      </button>
      {#if onClose}
        <button
          type="button"
          onclick={onClose}
          disabled={applying}
          class="gpu-press inline-flex h-7 w-7 items-center justify-center rounded-lg border opacity-75 hover:opacity-100 disabled:opacity-40"
          style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text-muted);"
          aria-label={t.cancel}
          title={t.cancel}
        >
          <X size={13} />
        </button>
      {/if}
    </div>
  </div>

  {#if expanded}
    <div
      transition:quickCollapseReveal|local={{ duration: 140 }}
      inert={locked}
      aria-disabled={locked}
      class="flex flex-col gap-3.5 border-t pt-3 transition-opacity duration-150 {locked
        ? 'pointer-events-none opacity-60'
        : ''}"
      style="border-color: var(--border);"
    >

      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">

        <div class="flex flex-col gap-1.5">
          <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
            {t.webFilterMinChaptersLabel}
          </span>
          <div class="flex flex-wrap items-center gap-1">
            {#each minChapterPresets as preset (String(preset))}
              {@const selected = (draft.minChapters ?? null) === preset}
              <button
                type="button"
                disabled={locked}
                onclick={() => setMinChaptersPreset(preset)}
                class="gpu-press rounded-md border px-2 py-1 text-[11px] font-medium disabled:pointer-events-none"
                style="border-color: {selected ? 'var(--accent)' : 'var(--border)'}; background-color: {selected
                  ? 'var(--accent-soft)'
                  : 'var(--surface-subtle)'}; color: {selected ? 'var(--accent)' : 'var(--text)'};"
              >
                {preset === null ? t.webFilterAnyOption : `≥${preset}`}
              </button>
            {/each}
            <input
              type="number"
              min="1"
              max="9999"
              disabled={locked}
              bind:value={customMinCh}
              oninput={() => {
                if (applying) return;
                const n = Number.parseInt(customMinCh.trim(), 10);
                draft = { ...draft, minChapters: Number.isFinite(n) && n > 0 ? n : null };
              }}
              placeholder="≥..."
              class="w-16 rounded-md border px-2 py-1 text-[11px] outline-none disabled:pointer-events-none"
              style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text);"
            />
          </div>
        </div>

        <label class="flex flex-col gap-1.5">
          <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
            {t.webFilterUpdatedLabel}
          </span>
          <select
            disabled={locked}
            value={draft.updatedWithin ?? "any"}
            onchange={(e) => setUpdatedWithin(e.currentTarget.value as UpdatedWithinFilter)}
            class="rounded-lg border px-2.5 py-1.5 text-xs font-medium outline-none disabled:pointer-events-none"
            style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text);"
          >
            <option value="any">{t.webFilterAnyOption}</option>
            <option value="last_24h">{t.webFilterUpdated24h}</option>
            <option value="last_7d">{t.webFilterUpdated7d}</option>
            <option value="last_30d">{t.webFilterUpdated30d}</option>
            <option value="last_365d">{t.webFilterUpdated365d}</option>
          </select>
        </label>

        {#each schema.extraAxes as axis (axis.key)}
          <label class="flex flex-col gap-1.5">
            <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
              {axis.label}
            </span>
            <select
              disabled={locked}
              value={draft.extra[axis.key] ?? axis.options[0]?.value ?? ""}
              onchange={(e) => setAxisValue(axis, e.currentTarget.value)}
              class="rounded-lg border px-2.5 py-1.5 text-xs font-medium outline-none disabled:pointer-events-none"
              style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text);"
            >
              {#each axis.options as opt (opt.value)}
                <option value={opt.value}>{opt.label}</option>
              {/each}
            </select>
          </label>
        {/each}
      </div>

      <div class="flex flex-col gap-2">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex flex-wrap items-center gap-2">
            <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
              {t.webFilterTagsLabel} ({schema.tags.length})
            </span>
            {#if schema.tags.length > 0}
              <span class="text-[10px] opacity-75" style="color: var(--text-muted);">
                {t.webFilterTagHint}
              </span>
            {/if}
          </div>

          {#if schema.tags.length > 10}
            <div
              class="flex items-center gap-1.5 rounded-lg border px-2 py-1"
              style="background-color: var(--surface-subtle); border-color: var(--border);"
            >
              <Search size={12} style="color: var(--text-muted);" />
              <input
                type="text"
                disabled={locked}
                bind:value={tagSearch}
                placeholder={t.webFilterTagSearchPlaceholder}
                class="w-32 bg-transparent text-[11px] outline-none disabled:pointer-events-none sm:w-40"
                style="color: var(--text);"
              />
              {#if tagSearch}
                <span transition:badgePop|local class="inline-flex">
                  <button
                    type="button"
                    disabled={locked}
                    onclick={() => {
                      if (applying) return;
                      tagSearch = "";
                    }}
                    class="gpu-press opacity-70 hover:opacity-100 disabled:pointer-events-none"
                    aria-label={t.clearUrlBtn}
                  >
                    <X size={11} />
                  </button>
                </span>
              {/if}
            </div>
          {/if}
        </div>

        {#if activeTagPills.length > 0}
          <div class="flex flex-wrap items-center gap-1.5">
            {#each activeTagPills as pill (`${pill.mode}:${pill.id}`)}
              <button
                type="button"
                disabled={locked}
                onclick={() => clearTag(pill.id)}
                class="gpu-press inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-semibold disabled:pointer-events-none"
                style={pill.mode === "include"
                  ? "background-color: var(--primary-fill); color: var(--primary-fg);"
                  : "background-color: var(--chip-bg); color: var(--red-text);"}
              >
                {#if pill.mode === "include"}
                  <Check size={11} />
                {:else}
                  <X size={11} />
                {/if}
                <span>{pill.label}</span>
                <X size={10} class="ml-0.5 opacity-75" />
              </button>
            {/each}
          </div>
        {/if}

        {#if loadingSchema && schema.tags.length === 0}
          <div class="flex items-center gap-2 py-1 text-[12px]" style="color: var(--text-muted);">
            <LatticeLoader size="xs" label={t.webFilterLoadingSchema} showTimer inline />
          </div>
        {:else if visibleTags.length > 0}
          <div class="flex flex-wrap gap-1.5">
            {#each visibleTags as tag (tag.id)}
              {@const st = tagState(tag.id)}
              <button
                type="button"
                disabled={locked}
                onclick={() => cycleTag(tag.id)}
                aria-pressed={st !== "off"}
                class="gpu-press inline-flex items-center gap-1 rounded-[10px] border px-2.5 py-1 text-[12px] font-semibold disabled:pointer-events-none"
                style={st === "include"
                  ? "border-color: var(--primary-fill); background-color: var(--primary-fill); color: var(--primary-fg);"
                  : st === "exclude"
                    ? "border-color: var(--border); background-color: var(--chip-bg); color: var(--red-text);"
                    : "border-color: var(--border); background-color: var(--surface-inset); color: var(--text);"}
              >
                {#if st === "include"}
                  <span in:badgePop|local={{ duration: 120, start: 0.6 }} class="inline-flex">
                    <Check size={12} />
                  </span>
                {:else if st === "exclude"}
                  <span in:badgePop|local={{ duration: 120, start: 0.6 }} class="inline-flex">
                    <X size={12} />
                  </span>
                {/if}
                <span>{tag.label}</span>
              </button>
            {/each}

            {#if !tagSearch.trim() && (hiddenTagCount > 0 || (showAllTags && filteredTags.length > 24))}
              <button
                type="button"
                disabled={locked}
                onclick={() => {
                  if (applying) return;
                  showAllTags = !showAllTags;
                }}
                class="gpu-press rounded-lg border px-2.5 py-1 text-xs font-semibold disabled:pointer-events-none"
                style="border-color: var(--border); background-color: var(--surface); color: var(--accent);"
              >
                {showAllTags
                  ? t.webFilterShowLessTags
                  : t.webFilterMoreTags(hiddenTagCount)}
              </button>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  {/if}
</section>
