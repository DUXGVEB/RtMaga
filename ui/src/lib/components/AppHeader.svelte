<script lang="ts">
  import { Bell, Moon, Sun } from "lucide-svelte";
  import logoImg from "../../assets/logo.png";
  import { badgePop, pressable } from "../motion";
  import { notificationsStore } from "../stores/notifications.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";

  const isDark = $derived(settingsStore.resolvedTheme === "dark");
  const t = $derived(settingsStore.t);

  function toggleTheme() {
    settingsStore.update((d) => {
      d.theme = isDark ? "light" : "dark";
    });
  }
</script>

<header
  class="z-20 flex shrink-0 items-center justify-between"
  style="padding-top: calc(10px + var(--safe-top)); padding-bottom: 8px; padding-left: max(16px, var(--safe-left)); padding-right: max(12px, var(--safe-right));"
>
  <button
    type="button"
    use:pressable
    onclick={() => router.goHome()}
    aria-label="RtMaga"
    class="press-spring flex min-h-[40px] items-center gap-2.5 text-left"
  >
    <img
      src={logoImg}
      alt="RtMaga"
      width="32"
      height="32"
      class="h-8 w-8 shrink-0 rounded-[8px] object-cover"
    />
    <span class="text-[20px] font-extrabold tracking-[-0.03em]" style="color: var(--text);">
      RtMaga
    </span>
  </button>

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
      onclick={() => notificationsStore.toggleDrawer()}
      aria-label={t.notifCenterTitle}
      class="press-spring relative flex h-10 w-10 items-center justify-center rounded-full"
      style="color: var(--text);"
    >
      <Bell size={20} strokeWidth={1.9} />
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
