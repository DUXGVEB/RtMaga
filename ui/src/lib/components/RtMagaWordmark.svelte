<script module lang="ts">
  // Module-scoped reactive launch flag: plays once per cold launch across responsive mobile/desktop
  // shells, and never replays when resizing, returning from Reader, or toggling the desktop sidebar.
  let launchIntroPending = $state(true);
  let launchIntroTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleLaunchComplete() {
    if (!launchIntroPending || launchIntroTimer !== null) return;
    launchIntroTimer = setTimeout(() => {
      launchIntroPending = false;
      launchIntroTimer = null;
    }, 520);
  }

  function finishLaunchIntro() {
    launchIntroPending = false;
    if (launchIntroTimer !== null) {
      clearTimeout(launchIntroTimer);
      launchIntroTimer = null;
    }
  }
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { prefersReducedMotion } from "../motion";
  import { shouldReduceSplashMotion } from "../splashTransition";
  import { settingsStore } from "../stores/settings.svelte";
  import { splashTransitionStore } from "../stores/splashTransition.svelte";

  let {
    class: className = "",
  }: {
    class?: string;
  } = $props();

  const reduced = $derived(
    shouldReduceSplashMotion(
      prefersReducedMotion() || Boolean(settingsStore.value.accessibility.reduceMotion)
    )
  );
  const waitingForSplash = $derived(
    launchIntroPending && !reduced && !splashTransitionStore.handoffStarted
  );
  const playLaunch = $derived(
    launchIntroPending && !reduced && splashTransitionStore.handoffStarted
  );

  $effect(() => {
    if (!launchIntroPending) return;
    if (reduced) {
      finishLaunchIntro();
      return;
    }
    if (splashTransitionStore.handoffStarted) {
      scheduleLaunchComplete();
    }
  });

  onDestroy(() => {
    if (launchIntroPending && splashTransitionStore.handoffStarted) {
      finishLaunchIntro();
    }
  });
</script>

<div class="brand-wordmark-mask flex min-w-0 max-w-full items-center {className}">
  <span
    class="block truncate text-sm font-bold tracking-tight"
    class:brand-wordmark-waiting={waitingForSplash}
    class:brand-wordmark-launch={playLaunch}
    onanimationend={finishLaunchIntro}
  >
    RtMaga
  </span>
</div>
