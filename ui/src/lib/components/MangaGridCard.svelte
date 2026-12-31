<script lang="ts">
  import { BookOpen } from "lucide-svelte";
  import { untrack } from "svelte";
  import { imgProxyUrl } from "../api";
  import { pressable } from "../motion";
  import { coverCache } from "../stores/coverCache.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";

  let {
    mangaId,
    title,
    coverToken,
    coverPending = false,
    priority = false,
    onCoverClick,
    onTitleClick,
  }: {
    mangaId: number;
    title: string;
    coverToken: string | null;
    coverPending?: boolean;
    priority?: boolean;
    onCoverClick: (coverEl: HTMLElement | null) => void;
    onTitleClick: (coverEl: HTMLElement | null) => void;
  } = $props();

  let coverError = $state(false);
  let coverLoaded = $state(
    untrack(() => Boolean(coverToken && coverCache.isDecoded(mangaId, coverToken)))
  );
  let coverSkipFade = $state(untrack(() => coverLoaded));
  let coverBoxEl = $state<HTMLButtonElement | null>(null);
  let coverImgEl = $state<HTMLImageElement | null>(null);

  $effect(() => {
    const tok = coverToken;
    const id = mangaId;
    coverError = false;
    const ready = Boolean(
      tok &&
        (coverCache.isDecoded(id, tok) ||
          untrack(() => Boolean(coverImgEl && coverImgEl.complete && coverImgEl.naturalWidth > 0)))
    );
    coverLoaded = ready;
    coverSkipFade = ready;
  });

  const showPendingLoader = $derived(Boolean(coverPending && !coverToken));
</script><div
  class="card-surface card-contain flex w-full flex-col overflow-hidden text-left"
>
  <button
    bind:this={coverBoxEl}
    type="button"
    use:pressable
    onclick={() => onCoverClick(coverBoxEl)}
    aria-label={title}
    class="card-press relative aspect-[4/5] w-full overflow-hidden text-left"
    style={showPendingLoader
      ? "background-color: #000000; color: #ffffff;"
      : "background-color: var(--surface-inset);"}
  >
    {#if showPendingLoader}
      <div class="flex h-full w-full items-center justify-center">
        <LatticeLoader size="sm" tone="inherit" />
      </div>
    {:else if coverToken && !coverError}
      {#if !coverLoaded}
        <div
          class="absolute inset-0 flex items-center justify-center"
          style="color: var(--text-muted);"
          aria-hidden="true"
        >
          <BookOpen size={26} strokeWidth={1.5} class="opacity-40" />
        </div>
      {/if}
      <img
        bind:this={coverImgEl}
        src={imgProxyUrl(coverToken)}
        alt={title}
        loading={priority ? "eager" : "lazy"}
        fetchpriority={priority ? "high" : undefined}
        decoding={coverSkipFade ? "sync" : "async"}
        onload={() => {
          if (coverToken) coverCache.markDecoded(mangaId, coverToken);
          coverLoaded = true;
        }}
        onerror={() => {
          coverError = true;
        }}
        class="h-full w-full object-cover {coverSkipFade ? '' : 'transition-opacity duration-200'} {coverLoaded
          ? 'opacity-100'
          : 'opacity-0'}"
      />
    {:else}
      <div
        class="flex h-full w-full items-center justify-center"
        style="color: var(--text-muted);"
        aria-hidden="true"
      >
        <BookOpen size={28} strokeWidth={1.5} class="opacity-45" />
      </div>
    {/if}
  </button>

  <button
    type="button"
    use:pressable
    onclick={() => onTitleClick(coverBoxEl)}
    class="press-spring flex min-h-[62px] w-full items-start px-3 py-2.5 text-left"
  >
    <span
      class="line-clamp-2 text-[14px] font-bold leading-[1.32]"
      style="color: var(--text);"
    >
      {title}
    </span>
  </button>
</div>
