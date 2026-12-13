<script lang="ts">
  import { AlertCircle, Check } from "lucide-svelte";

  export type LatticeStatus = "loading" | "success" | "error";
  export type LatticeSize = "xs" | "sm" | "md" | "lg";

  let {
    status = "loading",
    size = "md",
    label = "",
    showTimer = false,
    inline = false,
    tone = "accent",
  }: {
    status?: LatticeStatus;
    size?: LatticeSize;
    label?: string;
    showTimer?: boolean;
    inline?: boolean;
    tone?: "accent" | "inherit";
  } = $props();

  let elapsedMs = $state(0);
  let wrapEl = $state<HTMLElement | null>(null);
  let isVisible = $state(true);

  $effect(() => {
    const el = wrapEl;
    if (!el || typeof IntersectionObserver === "undefined") return;
    let inView = true;
    const sync = () => {
      isVisible = inView && (typeof document === "undefined" || !document.hidden);
    };
    const io = new IntersectionObserver(
      (entries) => {
        inView = entries.some((e) => e.isIntersecting);
        sync();
      },
      { rootMargin: "80px" }
    );
    io.observe(el);
    document.addEventListener("visibilitychange", sync);
    return () => {
      io.disconnect();
      document.removeEventListener("visibilitychange", sync);
    };
  });

  $effect(() => {
    if (!showTimer || status !== "loading" || !isVisible) {
      if (status === "loading" && !isVisible) return;
      if (status === "loading") elapsedMs = 0;
      return;
    }
    const started = performance.now() - elapsedMs;
    const id = window.setInterval(() => {
      elapsedMs = performance.now() - started;
    }, 100);
    return () => window.clearInterval(id);
  });

  const formattedTime = $derived(() => {
    const secs = elapsedMs / 1000;
    return `${secs.toFixed(1)}s`;
  });

  const pxSize = $derived(
    size === "xs" ? 13 : size === "sm" ? 16 : size === "lg" ? 36 : 22
  );

  const GRID_STEP: readonly number[] = [0, 1, 2, 1, 2, 3, 2, 3, 4];
</script>

<span
  bind:this={wrapEl}
  class="lattice-wrap"
  class:lattice-inline={inline}
  class:lattice-stack={!inline && (Boolean(label) || showTimer)}
  class:lattice-paused={!isVisible}
  role="status"
  aria-live="polite"
  aria-busy={status === "loading"}
>
  {#if status === "loading"}
    <span
      class="lattice-grid lattice-{size}"
      class:lattice-tone-mono={tone === "accent"}
      class:lattice-tone-inherit={tone === "inherit"}
      aria-hidden="true"
    >
      {#each GRID_STEP as step, idx (idx)}
        <span class="lattice-cell" style="--step: {step};"></span>
      {/each}
    </span>
  {:else if status === "success"}
    <span class="lattice-state" style="color: var(--text);" aria-hidden="true">
      <Check size={pxSize} strokeWidth={2.4} />
    </span>
  {:else}
    <span class="lattice-state" style="color: var(--red-text);" aria-hidden="true">
      <AlertCircle size={pxSize} strokeWidth={2.1} />
    </span>
  {/if}

  {#if label || (showTimer && status === "loading")}
    <span class="lattice-meta" class:lattice-meta-inline={inline}>
      {#if label}
        <span class="lattice-label">{label}</span>
      {/if}
      {#if showTimer && status === "loading"}
        <span class="lattice-timer">{formattedTime()}</span>
      {/if}
    </span>
  {/if}
</span>

<style>
  .lattice-wrap {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }

  .lattice-stack {
    flex-direction: column;
    gap: 14px;
  }

  .lattice-inline {
    flex-direction: row;
    gap: 6px;
  }

  .lattice-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    grid-template-rows: repeat(3, 1fr);
    flex-shrink: 0;
  }

  .lattice-tone-mono {
    color: var(--text);
  }

  .lattice-tone-inherit {
    color: currentColor;
  }

  .lattice-xs {
    width: 14px;
    height: 14px;
    gap: 2px;
  }

  .lattice-sm {
    width: 18px;
    height: 18px;
    gap: 2.5px;
  }

  .lattice-md {
    width: 26px;
    height: 26px;
    gap: 3px;
  }

  .lattice-lg {
    width: 38px;
    height: 38px;
    gap: 5px;
  }

  .lattice-cell {
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 3px;
    background-color: currentColor;
    animation: lattice-pulse 1050ms ease-in-out infinite;
    animation-delay: calc(var(--step) * 110ms);
  }

  .lattice-paused .lattice-cell {
    animation-play-state: paused !important;
  }

  @keyframes lattice-pulse {
    0%,
    100% {
      opacity: 0.2;
    }
    45% {
      opacity: 1;
    }
  }

  .lattice-state {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .lattice-meta {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    line-height: 1.3;
  }

  .lattice-meta-inline {
    flex-direction: row;
    gap: 6px;
  }

  .lattice-label {
    font-size: 13px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .lattice-timer {
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    color: var(--text-subtle);
  }

  @media (prefers-reduced-motion: reduce) {
    .lattice-cell {
      animation: none;
      opacity: 0.65;
    }
  }
</style>
