<script module lang="ts">
  // Module-scoped launch flag: plays once per app launch across responsive mobile/desktop shells,
  // and never replays when returning from the Reader or toggling the desktop sidebar.
  let launchIntroPending = true;
  let launchIntroTimer: ReturnType<typeof setTimeout> | null = null;

  function scheduleLaunchComplete() {
    if (!launchIntroPending || launchIntroTimer !== null) return;
    launchIntroTimer = setTimeout(() => {
      launchIntroPending = false;
      launchIntroTimer = null;
    }, 650);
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
  import { onDestroy, onMount } from "svelte";

  let {
    class: className = "",
  }: {
    class?: string;
  } = $props();

  const playLaunch = launchIntroPending;

  onMount(() => {
    if (playLaunch) {
      scheduleLaunchComplete();
    }
  });

  onDestroy(() => {
    if (playLaunch) {
      finishLaunchIntro();
    }
  });
</script>

<div class="brand-wordmark-mask flex min-w-0 max-w-full items-center {className}">
  <span
    class="block truncate text-sm font-bold tracking-tight"
    class:brand-wordmark-launch={playLaunch}
    onanimationend={finishLaunchIntro}
  >
    RtMaga
  </span>
</div>
