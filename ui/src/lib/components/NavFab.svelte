<script lang="ts">
  import {
    Bookmark,
    ChevronUp,
    Clock,
    Compass,
    Dices,
    ExternalLink,
    List,
    Search,
    Settings,
    SlidersHorizontal,
  } from "lucide-svelte";
  import { badgePop, fabPillMorph, pressable } from "../motion";
  import { randomMangaStore } from "../stores/randomManga.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";

  let {
    mode = "global",
    visible = true,
    bookmarked = false,
    onChapters,
    onBookmark,
    onReaderSettings,
    onOpenExternal,
  }: {
    mode?: "global" | "reader";
    visible?: boolean;
    bookmarked?: boolean;
    onChapters?: () => void;
    onBookmark?: () => void;
    onReaderSettings?: () => void;
    onOpenExternal?: () => void;
  } = $props();

  let open = $state(false);
  const t = $derived(settingsStore.t);

  $effect(() => {
    void router.current.name;
    void router.navPulse;
    open = false;
  });

  $effect(() => {
    if (!visible && open) {
      open = false;
    }
  });

  $effect(() => {
    if (!open) return;
    return router.registerBackInterceptor(() => {
      if (open) {
        open = false;
        return true;
      }
      return false;
    });
  });

  function close() {
    open = false;
  }

  function runAndClose(action: () => void) {
    open = false;
    action();
  }

  const routeName = $derived(router.current.name);
</script>

{#if visible}
  {#if open}
    <button
      type="button"
      aria-label={t.cancel}
      onclick={close}
      class="fixed inset-0 z-30 bg-transparent"
    ></button>
  {/if}

  <div
    class="pointer-events-none fixed z-40 flex items-end gap-3"
    style="right: max(16px, var(--safe-right)); bottom: calc(16px + var(--safe-bottom));"
  >
    {#if open && mode === "global"}
      <button
        type="button"
        use:pressable
        transition:badgePop|local={{ duration: 220, start: 0.72 }}
        onclick={() =>
          runAndClose(() =>
            randomMangaStore.open(routeName === "bookmarks" ? "bookmarks" : "all")
          )}
        aria-label={t.randomMangaTrigger}
        class="glass-surface press-spring pointer-events-auto flex h-12 w-12 items-center justify-center rounded-full"
        style="color: var(--text);"
      >
        <Dices size={20} strokeWidth={1.9} />
      </button>
    {/if}

    <div class="pointer-events-auto relative flex flex-col items-end">
      {#if open}
        <nav
          transition:fabPillMorph|local
          aria-label="Navigation"
          class="glass-surface flex w-[52px] flex-col items-center gap-1 rounded-full py-2.5"
        >
          {#if mode === "global"}
            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => router.goSearch())}
              aria-label="Search"
              class="fab-item press-spring"
              class:fab-item-active={routeName === "search"}
              style="--stagger: 0;"
            >
              <Search size={19} strokeWidth={routeName === "search" ? 2.3 : 1.9} />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => router.goSources())}
              aria-label={t.navSources}
              class="fab-item press-spring"
              class:fab-item-active={routeName === "sources" || routeName === "browse"}
              style="--stagger: 1;"
            >
              <Compass
                size={19}
                strokeWidth={routeName === "sources" || routeName === "browse" ? 2.3 : 1.9}
              />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => router.goBookmarks())}
              aria-label={t.navBookmarks}
              class="fab-item press-spring"
              class:fab-item-active={routeName === "bookmarks"}
              style="--stagger: 2;"
            >
              <Bookmark size={19} strokeWidth={routeName === "bookmarks" ? 2.3 : 1.9} />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => router.goHistory())}
              aria-label={t.navHistory}
              class="fab-item press-spring"
              class:fab-item-active={routeName === "history"}
              style="--stagger: 3;"
            >
              <Clock size={19} strokeWidth={routeName === "history" ? 2.3 : 1.9} />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => router.goSettings())}
              aria-label={t.navSettings}
              class="fab-item press-spring"
              class:fab-item-active={routeName === "settings"}
              style="--stagger: 4;"
            >
              <Settings size={19} strokeWidth={routeName === "settings" ? 2.3 : 1.9} />
            </button>
          {:else}
            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => onChapters?.())}
              aria-label={t.chaptersHeading}
              class="fab-item press-spring"
              style="--stagger: 0;"
            >
              <List size={19} strokeWidth={1.9} />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => onBookmark?.())}
              aria-label={t.navBookmarks}
              class="fab-item press-spring"
              class:fab-item-active={bookmarked}
              style="--stagger: 1;"
            >
              <Bookmark
                size={19}
                strokeWidth={bookmarked ? 2.2 : 1.9}
                fill={bookmarked ? "currentColor" : "none"}
              />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => onReaderSettings?.())}
              aria-label={t.readerSection}
              class="fab-item press-spring"
              style="--stagger: 2;"
            >
              <SlidersHorizontal size={19} strokeWidth={1.9} />
            </button>

            <button
              type="button"
              use:pressable
              onclick={() => runAndClose(() => onOpenExternal?.())}
              aria-label={t.openInBrowserBtn}
              class="fab-item press-spring"
              style="--stagger: 3;"
            >
              <ExternalLink size={19} strokeWidth={1.9} />
            </button>
          {/if}
        </nav>
      {:else}
        <button
          type="button"
          use:pressable
          transition:badgePop|local={{ duration: 170, start: 0.84 }}
          onclick={() => {
            open = true;
          }}
          aria-label="Menu"
          aria-expanded={open}
          class="glass-surface press-spring flex h-12 w-12 items-center justify-center rounded-full"
          style="color: var(--text);"
        >
          <ChevronUp size={20} strokeWidth={2.1} />
        </button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .fab-item {
    display: flex;
    width: 40px;
    height: 40px;
    align-items: center;
    justify-content: center;
    border-radius: 9999px;
    color: var(--text);
    background-color: transparent;
    animation: fab-item-in 210ms var(--ease-spring) both;
    animation-delay: calc(var(--stagger, 0) * 26ms);
  }

  .fab-item-active {
    background-color: var(--primary-fill);
    color: var(--primary-fg);
  }

  @keyframes fab-item-in {
    from {
      opacity: 0;
      transform: translate3d(0, 7px, 0) scale(0.84);
    }
    to {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
    }
  }
</style>
