<script lang="ts">
  import {
    Bell,
    Bookmark,
    Clock,
    Compass,
    Dices,
    Home,
    Moon,
    RefreshCw,
    Settings,
    Sun,
  } from "lucide-svelte";
  import RtMagaLogo from "./RtMagaLogo.svelte";
  import { badgePop } from "../motion";
  import { appReleaseStore } from "../stores/appRelease.svelte";
  import { notificationsStore } from "../stores/notifications.svelte";
  import { randomMangaStore } from "../stores/randomManga.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { updatesStore } from "../stores/updates.svelte";
  import { normalizeNavOrder } from "../themeAccent";

  const isDark = $derived(settingsStore.resolvedTheme === "dark");
  const t = $derived(settingsStore.t);
  const checkingAny = $derived(updatesStore.checking || appReleaseStore.checking);
  const navOrder = $derived(normalizeNavOrder(settingsStore.value.ui.navOrder));

  function toggleTheme() {
    settingsStore.update((d) => {
      d.theme = isDark ? "light" : "dark";
    });
  }
</script>

<!-- Compact Android landscape & tablet navigation rail (>= 768px) -->
<aside
  class="sidebar-shell sidebar-rail glass-chrome hidden h-full min-w-0 shrink-0 flex-col justify-between overflow-x-hidden overflow-y-auto border-r select-none md:flex"
  style="padding-top: calc(1rem + var(--safe-top)); padding-bottom: calc(1rem + var(--safe-bottom)); padding-left: max(0.5rem, var(--safe-left)); padding-right: 0.5rem; border-color: var(--border);"
>
  <div class="sidebar-top flex flex-col gap-5">
    <div class="flex flex-col items-center gap-1.5">
      <button
        type="button"
        onclick={() => router.goHome()}
        class="gpu-press flex min-w-0 items-center rounded-xl p-1.5 text-left"
        title="RtMaga"
        aria-label="RtMaga"
      >
        <span data-splash-logo-target="sidebar" class="relative z-10 inline-flex shrink-0">
          <RtMagaLogo size={32} class="shrink-0" />
        </span>
      </button>

      <div data-splash-reveal class="flex flex-col items-center gap-1">
        <button
          type="button"
          onclick={() => notificationsStore.toggleDrawer()}
          class="gpu-press relative flex h-10 w-10 shrink-0 items-center justify-center rounded-xl"
          style="background-color: {notificationsStore.drawerOpen
            ? 'var(--accent-soft)'
            : 'transparent'}; color: {notificationsStore.drawerOpen
            ? 'var(--accent)'
            : 'var(--text-muted)'};"
          title={t.notifCenterTitle}
          aria-label={t.notifCenterTitle}
        >
          <Bell size={18} />
          {#if notificationsStore.unreadCount > 0}
            <span
              transition:badgePop|local
              class="absolute top-1 right-1 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[10px] font-bold"
              style="background-color: var(--accent); color: var(--accent-fg);"
            >
              {notificationsStore.unreadCount > 99 ? "99+" : notificationsStore.unreadCount}
            </span>
          {/if}
        </button>
      </div>
    </div>

    <!-- Navigation: user-ordered destinations -->
    <nav data-splash-reveal class="flex flex-col gap-1.5" aria-label={t.navOrderSection}>
      {#each navOrder as dest (dest)}
        {#if dest === "home"}
          {@const active = router.current.name === "home" || router.current.name === "manga"}
          <button
            type="button"
            onclick={() => router.goHome()}
            class="nav-item nav-item-rail gpu-press"
            class:active
            aria-current={active ? "page" : undefined}
            title={t.navHome}
            aria-label={t.navHome}
          >
            <span class="nav-indicator" aria-hidden="true"></span>
            <span class="nav-icon-wrap" aria-hidden="true">
              <Home size={19} strokeWidth={active ? 2.2 : 1.85} />
            </span>
            {#if updatesStore.newCount > 0}
              <span
                transition:badgePop|local
                class="absolute top-1.5 right-1.5 flex h-4 min-w-4 items-center justify-center rounded-full px-1 text-[9px] font-bold"
                style="background-color: var(--accent); color: var(--accent-fg);"
              >
                {updatesStore.newCount}
              </span>
            {/if}
          </button>
        {:else if dest === "sources"}
          {@const active = router.current.name === "sources" || router.current.name === "browse"}
          <button
            type="button"
            onclick={() => router.goSources()}
            class="nav-item nav-item-rail gpu-press"
            class:active
            aria-current={active ? "page" : undefined}
            title={t.navSources}
            aria-label={t.navSources}
          >
            <span class="nav-indicator" aria-hidden="true"></span>
            <span class="nav-icon-wrap" aria-hidden="true">
              <Compass size={19} strokeWidth={active ? 2.2 : 1.85} />
            </span>
          </button>
        {:else if dest === "bookmarks"}
          {@const active = router.current.name === "bookmarks"}
          <button
            type="button"
            onclick={() => router.goBookmarks()}
            class="nav-item nav-item-rail gpu-press"
            class:active
            aria-current={active ? "page" : undefined}
            title={t.navBookmarks}
            aria-label={t.navBookmarks}
          >
            <span class="nav-indicator" aria-hidden="true"></span>
            <span class="nav-icon-wrap" aria-hidden="true">
              <Bookmark size={19} strokeWidth={active ? 2.2 : 1.85} />
            </span>
          </button>
        {:else if dest === "history"}
          {@const active = router.current.name === "history"}
          <button
            type="button"
            onclick={() => void router.goHistoryOrResume()}
            class="nav-item nav-item-rail gpu-press"
            class:active
            aria-current={active ? "page" : undefined}
            title={`${t.navHistory} — ${t.historyResumeHint}`}
            aria-label={t.navHistory}
          >
            <span class="nav-indicator" aria-hidden="true"></span>
            <span class="nav-icon-wrap" aria-hidden="true">
              <Clock size={19} strokeWidth={active ? 2.2 : 1.85} />
            </span>
          </button>
        {:else}
          {@const active = router.current.name === "settings"}
          <button
            type="button"
            onclick={() => router.goSettings()}
            class="nav-item nav-item-rail gpu-press"
            class:active
            aria-current={active ? "page" : undefined}
            title={t.navSettings}
            aria-label={t.navSettings}
          >
            <span class="nav-indicator" aria-hidden="true"></span>
            <span class="nav-icon-wrap" aria-hidden="true">
              <Settings size={19} strokeWidth={active ? 2.2 : 1.85} />
            </span>
          </button>
        {/if}
      {/each}

      <!-- Random Manga 3D Depth Carousel quick launcher -->
      <div class="my-1 border-t" style="border-color: var(--border);"></div>
      <button
        type="button"
        onclick={() => randomMangaStore.open(router.current.name === "bookmarks" ? "bookmarks" : "all")}
        class="nav-item nav-item-rail gpu-press"
        class:active={randomMangaStore.isOpen}
        title={t.randomMangaTrigger}
        aria-label={t.randomMangaTrigger}
      >
        <span class="nav-indicator" aria-hidden="true"></span>
        <span class="nav-icon-wrap" aria-hidden="true">
          <Dices size={19} strokeWidth={randomMangaStore.isOpen ? 2.2 : 1.85} />
        </span>
      </button>
    </nav>
  </div>

  <!-- Footer controls -->
  <div data-splash-reveal class="flex flex-col gap-1 border-t pt-3" style="border-color: var(--border);">
    <button
      type="button"
      onclick={() => updatesStore.toggleCheck()}
      class="nav-item nav-item-rail gpu-press text-xs"
      style={checkingAny ? "color: var(--accent);" : undefined}
      title={checkingAny ? t.cancel : t.checkUpdatesTooltip}
      aria-label={checkingAny ? t.cancel : t.checkUpdates}
    >
      <RefreshCw size={16} class={checkingAny ? "animate-spin" : ""} />
    </button>

    <button
      type="button"
      onclick={toggleTheme}
      class="nav-item nav-item-rail gpu-press text-xs"
      title={isDark ? t.lightMode : t.darkMode}
      aria-label={isDark ? t.lightMode : t.darkMode}
    >
      {#key isDark}
        <span in:badgePop|local={{ duration: 140, start: 0.72 }} class="inline-flex shrink-0">
          {#if isDark}
            <Sun size={16} />
          {:else}
            <Moon size={16} />
          {/if}
        </span>
      {/key}
    </button>
  </div>
</aside>

<style>
  .sidebar-rail {
    width: 4.5rem;
  }

  .nav-item {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    min-height: 2.75rem;
    padding: 0.55rem;
    border-radius: 0.75rem;
    font-size: 0.875rem;
    font-weight: 500;
    color: var(--text-muted);
    background: transparent;
    border: none;
    cursor: pointer;
    transition:
      transform var(--dur-press, 120ms) var(--ease-tactile, cubic-bezier(0.22, 1.35, 0.36, 1)),
      opacity var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1)),
      background-color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1)),
      color var(--dur-fast, 140ms) var(--ease-out, cubic-bezier(0.2, 0, 0, 1));
  }

  .nav-icon-wrap {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    transition: transform var(--dur-fast, 140ms) var(--ease-tactile, cubic-bezier(0.22, 1.35, 0.36, 1));
  }

  .nav-indicator {
    position: absolute;
    left: 0;
    top: 50%;
    width: 3px;
    height: 1.25rem;
    border-radius: 999px;
    background-color: var(--accent);
    opacity: 0;
    transform: translate3d(0, -50%, 0) scaleY(0.4);
    transition:
      opacity var(--dur-fast, 150ms) var(--ease-out, ease),
      transform var(--dur-base, 210ms) var(--ease-spring, ease);
  }

  .nav-item.active {
    background-color: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .nav-item.active .nav-icon-wrap {
    transform: scale(1.06);
  }

  .nav-item.active .nav-indicator {
    opacity: 1;
    transform: translate3d(0, -50%, 0) scaleY(1);
  }

  @media (prefers-reduced-motion: reduce) {
    .nav-item.active .nav-icon-wrap {
      transform: none;
    }
  }

  .nav-item:disabled {
    opacity: 0.55;
    cursor: default;
  }

  @media (max-height: 560px) {
    .sidebar-shell {
      padding-top: calc(0.5rem + var(--safe-top)) !important;
      padding-bottom: calc(0.5rem + var(--safe-bottom)) !important;
    }

    .sidebar-top {
      gap: 0.55rem;
    }

    .nav-item {
      min-height: 2.25rem;
      padding: 0.3rem 0.5rem;
      font-size: 0.8rem;
    }
  }
</style>
