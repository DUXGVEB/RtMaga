<script lang="ts">
  import { Bell, Moon, RefreshCw, Sun } from "lucide-svelte";
  import { badgePop, pressable } from "../motion";
  import { notificationsStore } from "../stores/notifications.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { updatesStore } from "../stores/updates.svelte";
  import MinimalistBookLogo from "./MinimalistBookLogo.svelte";

  let { logoHidden = false }: { logoHidden?: boolean } = $props();

  const isDark = $derived(settingsStore.resolvedTheme === "dark");
  const t = $derived(settingsStore.t);

  let bellIconEl = $state<HTMLSpanElement | null>(null);
  let bellAnim: Animation | null = null;

  function triggerBellRing() {
    if (!bellIconEl || typeof bellIconEl.animate !== "function") return;
    try {
      bellAnim?.cancel();
    } catch {
    }
    bellAnim = bellIconEl.animate(
      [
        { transform: "rotate(0deg)" },
        { transform: "rotate(-20deg)", offset: 0.14 },
        { transform: "rotate(17deg)", offset: 0.3 },
        { transform: "rotate(-13deg)", offset: 0.48 },
        { transform: "rotate(9deg)", offset: 0.66 },
        { transform: "rotate(-5deg)", offset: 0.82 },
        { transform: "rotate(2deg)", offset: 0.92 },
        { transform: "rotate(0deg)" },
      ],
      {
        duration: 560,
        easing: "ease-out",
      }
    );
  }

  function toggleTheme() {
    settingsStore.update((d) => {
      d.theme = isDark ? "light" : "dark";
    });
  }
</script><header
  class="app-header-bar absolute top-0 right-0 left-0 z-30 flex shrink-0 items-center justify-between"
  style="padding-top: calc(10px + var(--safe-top)); padding-bottom: 8px; padding-left: max(16px, var(--safe-left)); padding-right: max(12px, var(--safe-right));"
>
  <div class="flex min-h-[40px] items-center gap-1.5">
    <MinimalistBookLogo
      size={44}
      hitboxWidth={36}
      hitboxHeight={40}
      interactive
      hidden={logoHidden}
      slotAttr
      ariaLabel="RtMaga"
    />
    <button
      type="button"
      use:pressable
      onclick={() => router.goHome()}
      aria-label="RtMaga"
      class="press-spring flex min-h-[40px] items-center pr-1 text-left"
    >
      <span class="text-[20px] font-extrabold tracking-[-0.03em]" style="color: var(--text);">
        RtMaga
      </span>
    </button>
  </div>

  <div class="flex shrink-0 items-center gap-1">
    <button
      type="button"
      use:pressable
      onclick={toggleTheme}
      aria-label={isDark ? t.lightMode : t.darkMode}
      class="press-spring flex h-10 w-10 items-center justify-center rounded-full"
      style="color: var(--text);"
    >
      {#key isDark}
        <span in:badgePop|local={{ duration: 150, start: 0.78 }} class="inline-flex">
          {#if isDark}
            <Moon size={20} strokeWidth={1.9} />
          {:else}
            <Sun size={20} strokeWidth={1.9} />
          {/if}
        </span>
      {/key}
    </button>

    <button
      type="button"
      use:pressable
      onclick={() => updatesStore.toggleChapterCheck()}
      aria-label={updatesStore.checking ? t.cancel : t.checkUpdates}
      title={updatesStore.checking ? t.cancel : t.checkUpdatesTooltip}
      aria-pressed={updatesStore.checking}
      class="press-spring flex h-10 w-10 items-center justify-center rounded-full"
      style="color: {updatesStore.checking ? 'var(--primary-fill)' : 'var(--text)'};"
    >
      <RefreshCw size={19} strokeWidth={1.9} class={updatesStore.checking ? "animate-spin" : ""} />
    </button>

    <button
      type="button"
      use:pressable
      onclick={() => {
        triggerBellRing();
        notificationsStore.toggleDrawer();
      }}
      aria-label={t.notifCenterTitle}
      class="press-spring relative flex h-10 w-10 items-center justify-center rounded-full"
      style="color: var(--text);"
    >
      <span bind:this={bellIconEl} class="inline-flex origin-[50%_18%]">
        <Bell size={20} strokeWidth={1.9} />
      </span>
      {#if notificationsStore.unreadCount > 0}
        <span
          transition:badgePop|local
          class="absolute top-2 right-2 h-2 w-2 rounded-full"
          style="background-color: var(--primary-fill);"
        ></span>
      {/if}
    </button>
  </div>
</header>
