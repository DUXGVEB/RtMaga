<script lang="ts">
  import { onDestroy } from "svelte";
  import { api } from "../api";
  import { bgMediaUrl } from "../backgroundMedia";
  import { settingsStore } from "../stores/settings.svelte";

  let { active = true }: { active?: boolean } = $props();

  let videoEl = $state<HTMLVideoElement | null>(null);
  let mediaError = $state(false);
  let videoReady = $state(false);
  let pendingUnmuteGesture = false;

  const bg = $derived(settingsStore.value.ui.background);
  const isDark = $derived(settingsStore.resolvedTheme === "dark");
  const hasMedia = $derived(active && bg.kind !== "none" && Boolean(bg.fileName) && !mediaError);
  const mediaUrl = $derived(
    bg.fileName ? bgMediaUrl("active", bg.fileName, bg.revision) : ""
  );
  const blurPx = $derived(isDark ? bg.darkBlurPx : bg.lightBlurPx);
  const blurScale = $derived(blurPx > 0 ? 1 + Math.min(0.14, blurPx * 0.006) : 1);

  $effect(() => {
    void bg.fileName;
    void bg.revision;
    void bg.kind;
    mediaError = false;
    videoReady = false;
  });

  $effect(() => {
    if (typeof document === "undefined") return;
    document.documentElement.dataset.customBg = hasMedia ? "true" : "false";
    delete document.documentElement.dataset.customBgClear;
  });

  $effect(() => {
    const el = videoEl;
    const shouldPlay = hasMedia && bg.kind === "video";
    const wantMuted = bg.videoMuted;
    if (!el || !shouldPlay) return;

    const tryPlay = () => {
      if (document.hidden) {
        el.pause();
        return;
      }
      el.defaultMuted = wantMuted;
      el.muted = wantMuted;
      const promise = el.play();
      if (promise && typeof promise.catch === "function") {
        promise.catch(() => {
          if (!wantMuted) {
            el.muted = true;
            pendingUnmuteGesture = true;
            void el.play().catch(() => {});
          }
        });
      }
    };

    if (el.readyState >= 2) {
      videoReady = true;
    }
    tryPlay();

    const onLoadedMeta = () => {
      tryPlay();
    };
    const onCanPlay = () => {
      videoReady = true;
      tryPlay();
    };
    const onEnded = () => {
      el.currentTime = 0;
      tryPlay();
    };

    const onVisibility = () => {
      if (document.hidden) {
        el.pause();
      } else {
        tryPlay();
      }
    };

    const onUserGesture = () => {
      if (!pendingUnmuteGesture || bg.videoMuted) return;
      pendingUnmuteGesture = false;
      el.muted = false;
      void el.play().catch(() => {});
    };

    el.addEventListener("loadedmetadata", onLoadedMeta);
    el.addEventListener("canplay", onCanPlay);
    el.addEventListener("ended", onEnded);
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("pointerdown", onUserGesture, { passive: true });
    return () => {
      pendingUnmuteGesture = false;
      el.removeEventListener("loadedmetadata", onLoadedMeta);
      el.removeEventListener("canplay", onCanPlay);
      el.removeEventListener("ended", onEnded);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("pointerdown", onUserGesture);
    };
  });

  onDestroy(() => {
    if (typeof document !== "undefined") {
      document.documentElement.dataset.customBg = "false";
      delete document.documentElement.dataset.customBgClear;
    }
  });
</script>{#if hasMedia}
  <div
    class="pointer-events-none fixed inset-0 z-0 overflow-hidden"
    style="background-color: var(--bg);"
    aria-hidden="true"
  >
    {#if bg.kind === "image"}
      <img
        src={mediaUrl}
        alt=""
        decoding="async"
        onerror={() => {
          mediaError = true;
        }}
        class="h-full w-full object-cover"
        style={blurPx > 0
          ? `filter: blur(${blurPx}px); transform: scale(${blurScale.toFixed(3)});`
          : ""}
      />
    {:else if bg.kind === "video"}
      {#key `${bg.fileName}:${bg.revision}`}
        <video
          bind:this={videoEl}
          src={mediaUrl}
          autoplay
          loop
          playsinline
          disablepictureinpicture
          disableremoteplayback
          muted={bg.videoMuted}
          preload="auto"
          onloadeddata={() => {
            videoReady = true;
          }}
          oncanplay={() => {
            videoReady = true;
          }}
          onplaying={() => {
            videoReady = true;
          }}
          onerror={() => {
            if (videoEl && !videoEl.muted) {
              videoEl.muted = true;
              void videoEl.play().catch(() => {
                mediaError = true;
              });
              return;
            }
            const code = videoEl?.error?.code ?? 0;
            const msg = videoEl?.error?.message ?? "video playback error";
            void api
              .logClientError({
                level: "error",
                category: "background_video",
                message: `Background video failed (code=${code}): ${msg}`.slice(0, 500),
                detail: mediaUrl,
              })
              .catch(() => {});
            mediaError = true;
          }}
          class="h-full w-full object-cover transition-opacity duration-200 {videoReady
            ? 'opacity-100'
            : 'opacity-0'}"
          style={blurPx > 0
            ? `filter: blur(${blurPx}px); transform: scale(${blurScale.toFixed(3)});`
            : ""}
        ></video>
      {/key}
    {/if}

    <div
      class="absolute inset-0 transition-colors duration-200"
      style="background-color: {isDark ? 'rgba(10, 10, 14, 0.40)' : 'rgba(244, 244, 247, 0.46)'};"
    ></div>
  </div>
{/if}
