<script lang="ts">
  import {
    Bookmark,
    ChevronUp,
    Clock,
    Compass,
    Dices,
    ExternalLink,
    Home,
    List,
    Search,
    Settings,
    SlidersHorizontal,
  } from "lucide-svelte";
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import { popoverPop } from "../motion";
  import { acquireBodyScrollLock, releaseBodyScrollLock } from "../portal";
  import {
    clamp,
    computeMorphClipInset,
    computeMorphContentMetrics,
    createMorphSpringSet,
    lerp,
    mapRange,
    registerSpringDriver,
    Spring,
    SPRING_PRESETS,
    type SpringDriverHandle,
  } from "../springEngine";
  import { fetchFailureStore } from "../stores/fetchFailure.svelte";
  import { randomMangaStore } from "../stores/randomManga.svelte";
  import { router } from "../stores/router.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { normalizeNavOrder } from "../themeAccent";
  import type { NavDestination } from "../types";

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

  const BTN_SIZE = 52;
  const MENU_W = 60;
  const MENU_R = 30;
  const ITEM_H = 44;
  const MENU_PAD_Y = 8;
  const DIVIDER_TOTAL_H = 15;
  const STAGE_PAD_LT = 38;
  const STAGE_PAD_RB = 10;

  const svgUid = `nav-morph-${Math.random().toString(36).slice(2, 8)}`;

  const t = $derived(settingsStore.t);
  const isDark = $derived(settingsStore.resolvedTheme === "dark");
  const isLeftAnchored = $derived(settingsStore.value.accessibility.oneHandedMode === "left");
  const orderedDestinations = $derived(normalizeNavOrder(settingsStore.value.ui.navOrder));
  const routeName = $derived(router.current.name);

  const naturalMenuH = $derived(
    mode === "global"
      ? 8 * ITEM_H + DIVIDER_TOTAL_H + MENU_PAD_Y * 2
      : 4 * ITEM_H + MENU_PAD_Y * 2
  );

  let viewportH = $state(typeof window !== "undefined" ? window.innerHeight : 800);
  const menuH = $derived(Math.max(180, Math.min(naturalMenuH, Math.floor(viewportH - 120))));
  const stageW = MENU_W + STAGE_PAD_LT + STAGE_PAD_RB;
  const stageH = $derived(menuH + STAGE_PAD_LT + STAGE_PAD_RB);
  const anchorRight = stageW - STAGE_PAD_RB;
  const anchorBottom = $derived(stageH - STAGE_PAD_RB);

  let open = $state(false);

  let backdropEl = $state<HTMLButtonElement | null>(null);
  let glassBackdropEl = $state<HTMLDivElement | null>(null);
  let morphRectEl = $state<SVGRectElement | null>(null);
  let menuClipEl = $state<HTMLDivElement | null>(null);
  let menuContentEl = $state<HTMLElement | null>(null);
  let chevronLayerEl = $state<HTMLDivElement | null>(null);
  let openHitBtnEl = $state<HTMLButtonElement | null>(null);

  const morphSprings = createMorphSpringSet(0);
  const spPress = new Spring(1);
  const spCloseBounce = new Spring(1);

  let wasClosing = false;
  let closeBounceTriggered = false;
  let openedAtMs = 0;
  let pressPointerId: number | null = null;
  let pressStartX = 0;
  let pressStartY = 0;
  let pressDragged = false;
  let driver: SpringDriverHandle | null = null;
  let scrollLockHeld = false;

  function syncScrollLock(locked: boolean) {
    if (locked === scrollLockHeld) return;
    scrollLockHeld = locked;
    if (locked) acquireBodyScrollLock();
    else releaseBodyScrollLock();
  }

  function destLabel(dest: NavDestination): string {
    switch (dest) {
      case "home":
        return t.navHome;
      case "sources":
        return t.navSources;
      case "bookmarks":
        return t.navBookmarks;
      case "history":
        return t.navHistory;
      case "settings":
        return t.navSettings;
    }
  }

  function isDestActive(dest: NavDestination): boolean {
    if (dest === "sources") return routeName === "sources" || routeName === "browse";
    return routeName === dest;
  }

  const routeActiveIndex = $derived.by(() => {
    if (mode === "global") {
      if (randomMangaStore.isOpen) return 7;
      if (fetchFailureStore.urlToWebViewOpen) return 6;
      if (routeName === "search") return 5;
      const idx = orderedDestinations.findIndex((d) => isDestActive(d));
      return idx >= 0 ? idx : -1;
    }
    return bookmarked ? 1 : -1;
  });

  const displayActiveIndex = $derived(routeActiveIndex);

  function renderFrame() {
    const { pW, pH, pR, pAvg } = morphSprings.progress();
    const curMenuH = menuH;
    const curStageH = stageH;
    const curAnchorBottom = anchorBottom;

    const closeFactor = clamp(1 - pH * 2.2, 0, 1);
    const circleScale = lerp(1, spPress.x * spCloseBounce.x, closeFactor);

    let curW = lerp(BTN_SIZE, MENU_W, pW) * circleScale;
    let curH = lerp(BTN_SIZE, curMenuH, pH) * circleScale;
    curW = Math.max(12, curW);
    curH = Math.max(12, curH);

    const centerShift = (1 - circleScale) * BTN_SIZE * 0.5 * closeFactor;
    const rectX = isLeftAnchored
      ? STAGE_PAD_RB + centerShift
      : anchorRight - centerShift - curW;
    const rectBottom = curAnchorBottom - centerShift;
    const rectY = rectBottom - curH;

    const maxR = Math.min(curW, curH) * 0.5;
    const curR = clamp(lerp(BTN_SIZE * 0.5, MENU_R, clamp(pR, 0, 1.1)), 6, maxR);

    if (morphRectEl) {
      morphRectEl.setAttribute("x", rectX.toFixed(3));
      morphRectEl.setAttribute("y", rectY.toFixed(3));
      morphRectEl.setAttribute("width", curW.toFixed(3));
      morphRectEl.setAttribute("height", curH.toFixed(3));
      morphRectEl.setAttribute("rx", curR.toFixed(3));
      morphRectEl.setAttribute("ry", curR.toFixed(3));
    }

    const menuInteractive = open && pAvg > 0.5;

    if (menuClipEl || glassBackdropEl) {
      const clipVal = computeMorphClipInset(stageW, curStageH, rectX, rectY, curW, curH, curR);
      if (glassBackdropEl) {
        glassBackdropEl.style.clipPath = clipVal;
      }
      if (menuClipEl) {
        menuClipEl.style.clipPath = clipVal;
        menuClipEl.style.pointerEvents = menuInteractive ? "auto" : "none";
      }
    }

    if (menuContentEl) {
      const { scale: contentScale, opacity: contentOpacity } = computeMorphContentMetrics(
        pAvg,
        open
      );

      const tx = rectX + (curW - MENU_W) * 0.5;
      const ty = rectY + (curH - curMenuH) * 0.5;
      menuContentEl.style.transform = `translate3d(${tx.toFixed(2)}px, ${ty.toFixed(2)}px, 0) scale3d(${contentScale.toFixed(4)}, ${contentScale.toFixed(4)}, 1)`;
      menuContentEl.style.opacity = contentOpacity.toFixed(3);
      menuContentEl.style.pointerEvents = menuInteractive ? "auto" : "none";
    }

    if (chevronLayerEl) {
      const chevOpacity = mapRange(pAvg, 0.0, 0.25, 1, 0);
      const chevScale = mapRange(pAvg, 0.0, 0.25, 1, 0.68) * circleScale;
      const chevX = rectX + (curW - BTN_SIZE) * 0.5;
      const chevY = rectY + (curH - BTN_SIZE) * 0.5;
      chevronLayerEl.style.transform = `translate3d(${chevX.toFixed(2)}px, ${chevY.toFixed(2)}px, 0) scale3d(${chevScale.toFixed(4)}, ${chevScale.toFixed(4)}, 1)`;
      chevronLayerEl.style.opacity = chevOpacity.toFixed(3);
    }

    if (openHitBtnEl) {
      openHitBtnEl.style.pointerEvents = !open && pAvg < 0.25 ? "auto" : "none";
    }

    if (backdropEl) {
      const scrimOpacity = clamp(pAvg, 0, 1);
      backdropEl.style.opacity = scrimOpacity.toFixed(3);
      backdropEl.style.pointerEvents = open ? "auto" : "none";
      backdropEl.style.visibility = scrimOpacity > 0.005 || open ? "visible" : "hidden";
    }
  }

  function setOpen(nextOpen: boolean) {
    if (nextOpen === open && morphSprings.spH.target === (nextOpen ? 1 : 0)) return;
    open = nextOpen;
    syncScrollLock(nextOpen && visible);
    morphSprings.setTarget(nextOpen ? 1 : 0);

    if (!nextOpen) {
      wasClosing = true;
      closeBounceTriggered = false;
    } else {
      openedAtMs = typeof performance !== "undefined" ? performance.now() : Date.now();
      wasClosing = false;
      spCloseBounce.target = 1;
    }
    driver?.wake();
  }

  function onBackdropClick(e: MouseEvent) {
    e.stopPropagation();
    if (!open) return;
    const now = typeof performance !== "undefined" ? performance.now() : Date.now();
    if (e.detail !== 0 && now - openedAtMs < 180) return;
    setOpen(false);
  }

  function handleSelectItem(alreadyActive: boolean, action: () => void) {
    setOpen(false);
    if (!alreadyActive) {
      action();
    }
  }

  function navigateDest(dest: NavDestination) {
    switch (dest) {
      case "home":
        router.goHome();
        break;
      case "sources":
        router.goSources();
        break;
      case "bookmarks":
        router.goBookmarks();
        break;
      case "history":
        router.goHistory();
        break;
      case "settings":
        router.goSettings();
        break;
    }
  }

  function onOpenPointerDown(e: PointerEvent) {
    if (open) return;
    if (e.pointerType === "mouse" && e.button !== 0) return;
    e.stopPropagation();
    pressPointerId = e.pointerId;
    pressStartX = e.clientX;
    pressStartY = e.clientY;
    pressDragged = false;
    spPress.target = 0.9;
    driver?.wake();
  }

  function onOpenPointerMove(e: PointerEvent) {
    if (pressPointerId !== e.pointerId) return;
    if (Math.hypot(e.clientX - pressStartX, e.clientY - pressStartY) > 18) {
      pressDragged = true;
      releaseOpenPress();
    }
  }

  function onOpenPointerUp(e: PointerEvent) {
    if (pressPointerId !== e.pointerId) return;
    e.stopPropagation();
    if (Math.hypot(e.clientX - pressStartX, e.clientY - pressStartY) > 18) {
      pressDragged = true;
    }
    pressPointerId = null;
    spPress.target = 1.0;
    driver?.wake();
  }

  function onOpenClick(e: MouseEvent) {
    e.stopPropagation();
    const dragged = e.detail !== 0 && pressDragged;
    pressDragged = false;
    if (dragged || open) return;
    setOpen(true);
  }

  function releaseOpenPress() {
    if (pressPointerId === null && spPress.target === 1) return;
    pressPointerId = null;
    spPress.target = 1.0;
    driver?.wake();
  }

  onMount(() => {
    const onResize = () => {
      viewportH = window.innerHeight;
      renderFrame();
    };
    window.addEventListener("resize", onResize, { passive: true });

    driver = registerSpringDriver({
      step(fixedDt) {
        morphSprings.step(fixedDt, open);
        spPress.step(fixedDt, SPRING_PRESETS.press.stiffness, 0.65);
        spCloseBounce.step(
          fixedDt,
          SPRING_PRESETS.closeBounce.stiffness,
          SPRING_PRESETS.closeBounce.dampingRatio
        );

        if (
          wasClosing &&
          !closeBounceTriggered &&
          morphSprings.spH.x < 0.08 &&
          morphSprings.spH.v < -0.5
        ) {
          closeBounceTriggered = true;
          spCloseBounce.v = -2.2;
        }
      },
      render: renderFrame,
      isSettled() {
        return (
          morphSprings.isSettled(0.0005, 0.002) &&
          spPress.isSettled(0.0005, 0.002) &&
          spCloseBounce.isSettled(0.0005, 0.002)
        );
      },
      onSettle() {
        const target = open ? 1 : 0;
        morphSprings.snap(target);
        spPress.snap(1);
        spCloseBounce.snap(1);
        renderFrame();
      },
    });

    void tick().then(() => {
      renderFrame();
    });

    return () => {
      window.removeEventListener("resize", onResize);
    };
  });

  onDestroy(() => {
    syncScrollLock(false);
    driver?.destroy();
    driver = null;
  });

  $effect(() => {
    void router.current.name;
    void router.navPulse;
    untrack(() => {
      if (open) {
        setOpen(false);
      }
    });
  });

  $effect(() => {
    if (!visible) {
      pressPointerId = null;
      pressDragged = false;
      open = false;
      syncScrollLock(false);
      wasClosing = false;
      closeBounceTriggered = false;
      morphSprings.snap(0);
      spPress.snap(1);
      spCloseBounce.snap(1);
      driver?.sleep();
    }
  });

  $effect(() => {
    void menuH;
    void visible;
    void isLeftAnchored;
    renderFrame();
  });

  $effect(() => {
    if (!open) return;
    return router.registerBackInterceptor(() => {
      if (open) {
        setOpen(false);
        return true;
      }
      return false;
    });
  });
</script>{#if visible}
  <button
    bind:this={backdropEl}
    type="button"
    data-no-touch-guard
    aria-label={t.cancel}
    ontouchmove={(e) => {
      if (open) e.preventDefault();
    }}
    onclick={onBackdropClick}
    class="nav-morph-backdrop fixed inset-0 z-30"
  ></button>

  <div
    transition:popoverPop|local={{ duration: 360, y: 12, start: 0.88 }}
    class="nav-morph-stage pointer-events-none fixed z-40"
    style="width: {stageW}px; height: {stageH}px; {isLeftAnchored
      ? `left: calc(max(16px, var(--safe-left)) - ${STAGE_PAD_RB}px);`
      : `right: calc(max(16px, var(--safe-right)) - ${STAGE_PAD_RB}px);`} bottom: calc(26px + var(--safe-bottom) - {STAGE_PAD_RB}px);"
  >
    <div bind:this={glassBackdropEl} class="nav-morph-glass" aria-hidden="true"></div>

    <svg
      class="nav-morph-svg"
      viewBox="0 0 {stageW} {stageH}"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="{svgUid}-rim" x1="0" y1="0" x2="0" y2="1">
          <stop
            offset="0%"
            stop-color={isDark ? "rgba(255,255,255,0.28)" : "rgba(255,255,255,0.94)"}
          />
          <stop
            offset="38%"
            stop-color={isDark ? "rgba(255,255,255,0.11)" : "rgba(0,0,0,0.08)"}
          />
          <stop
            offset="100%"
            stop-color={isDark ? "rgba(255,255,255,0.08)" : "rgba(0,0,0,0.12)"}
          />
        </linearGradient>

        <linearGradient id="{svgUid}-surface" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--nav-morph-top)" />
          <stop offset="32%" stop-color="var(--nav-morph-mid)" />
          <stop offset="100%" stop-color="var(--nav-morph-bottom)" />
        </linearGradient>

        <filter id="{svgUid}-shadow" x="-30%" y="-25%" width="160%" height="160%">
          <feDropShadow
            dx="0"
            dy="12"
            stdDeviation="14"
            flood-color="#000000"
            flood-opacity={isDark ? "0.62" : "0.18"}
          />
        </filter>
      </defs>

      <rect
        bind:this={morphRectEl}
        x={isLeftAnchored ? STAGE_PAD_RB : anchorRight - BTN_SIZE}
        y={anchorBottom - BTN_SIZE}
        width={BTN_SIZE}
        height={BTN_SIZE}
        rx={BTN_SIZE * 0.5}
        ry={BTN_SIZE * 0.5}
        fill="url(#{svgUid}-surface)"
        stroke="url(#{svgUid}-rim)"
        stroke-width="1.15"
        filter="url(#{svgUid}-shadow)"
      />
    </svg>

    <div bind:this={menuClipEl} class="nav-morph-clip">
      <nav
        bind:this={menuContentEl}
        aria-label="Navigation"
        class="nav-morph-content reader-no-scrollbar"
        style="width: {MENU_W}px; height: {menuH}px;"
      >
        <div class="nav-morph-list">
          {#if mode === "global"}
            {#each orderedDestinations as dest, idx (dest)}
              {@const active = displayActiveIndex === idx}
              {@const isCurrentRoute = isDestActive(dest) && !randomMangaStore.isOpen}
              <button
                type="button"
                data-no-touch-guard
                data-nav-idx={idx}
                onclick={() => handleSelectItem(isCurrentRoute, () => navigateDest(dest))}
                aria-current={isCurrentRoute ? "page" : undefined}
                aria-label={destLabel(dest)}
                title={destLabel(dest)}
                class="nav-morph-item"
                class:is-active={active}
              >
                <span class="nav-morph-icon">
                  {#if dest === "home"}
                    <Home size={19} strokeWidth={active ? 2.25 : 1.9} />
                  {:else if dest === "sources"}
                    <Compass size={19} strokeWidth={active ? 2.25 : 1.9} />
                  {:else if dest === "bookmarks"}
                    <Bookmark size={19} strokeWidth={active ? 2.25 : 1.9} />
                  {:else if dest === "history"}
                    <Clock size={19} strokeWidth={active ? 2.25 : 1.9} />
                  {:else}
                    <Settings size={19} strokeWidth={active ? 2.25 : 1.9} />
                  {/if}
                </span>
              </button>
            {/each}

            <div class="nav-morph-divider" aria-hidden="true"></div>

            {@const searchActive = displayActiveIndex === 5}
            <button
              type="button"
              data-no-touch-guard
              data-nav-idx="5"
              onclick={() =>
                handleSelectItem(
                  routeName === "search" && !randomMangaStore.isOpen && !fetchFailureStore.urlToWebViewOpen,
                  () => router.goSearch()
                )}
              aria-current={routeName === "search" ? "page" : undefined}
              aria-label={t.sourcesSearchBtn}
              title={t.sourcesSearchBtn}
              class="nav-morph-item"
              class:is-active={searchActive}
            >
              <span class="nav-morph-icon">
                <Search size={19} strokeWidth={searchActive ? 2.25 : 1.95} />
              </span>
            </button>

            {@const urlWebViewActive = displayActiveIndex === 6}
            <button
              type="button"
              data-no-touch-guard
              data-nav-idx="6"
              onclick={() =>
                handleSelectItem(fetchFailureStore.urlToWebViewOpen, () =>
                  fetchFailureStore.openUrlToWebViewModal()
                )}
              aria-label={t.urlToWebViewBtn}
              title={t.urlToWebViewBtn}
              class="nav-morph-item"
              class:is-active={urlWebViewActive}
            >
              <span class="nav-morph-icon">
                <svg
                  width="19"
                  height="19"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  stroke-width={urlWebViewActive ? 2.2 : 1.9}
                  stroke-linecap="round"
                  stroke-linejoin="round"
                  aria-hidden="true"
                >
                  <path d="M 15.02 15.55 A 7.2 7.2 0 1 1 17.05 7.98" />
                  <path d="M 15.3 15.3 L 21.2 21.2" />
                  <circle cx="17.0" cy="12.2" r="3.8" />
                  <polygon points="18.35 10.85 17.6 12.8 15.65 13.55 16.4 11.6 18.35 10.85" />
                </svg>
              </span>
            </button>

            {@const randomActive = displayActiveIndex === 7}
            <button
              type="button"
              data-no-touch-guard
              data-nav-idx="7"
              onclick={() =>
                handleSelectItem(randomMangaStore.isOpen, () =>
                  randomMangaStore.open(routeName === "bookmarks" ? "bookmarks" : "all")
                )}
              aria-label={t.randomMangaTrigger}
              title={t.randomMangaTrigger}
              class="nav-morph-item"
              class:is-active={randomActive}
            >
              <span class="nav-morph-icon">
                <Dices size={19} strokeWidth={randomActive ? 2.25 : 1.9} />
              </span>
            </button>
          {:else}
            <button
              type="button"
              data-no-touch-guard
              data-nav-idx="0"
              onclick={() => handleSelectItem(false, () => onChapters?.())}
              aria-label={t.chaptersHeading}
              title={t.chaptersHeading}
              class="nav-morph-item"
              class:is-active={displayActiveIndex === 0}
            >
              <span class="nav-morph-icon">
                <List size={19} strokeWidth={1.95} />
              </span>
            </button>

            <button
              type="button"
              data-no-touch-guard
              data-nav-idx="1"
              onclick={() => handleSelectItem(false, () => onBookmark?.())}
              aria-label={t.navBookmarks}
              title={t.navBookmarks}
              class="nav-morph-item"
              class:is-active={displayActiveIndex === 1}
            >
              <span class="nav-morph-icon">
                <Bookmark
                  size={19}
                  strokeWidth={bookmarked ? 2.25 : 1.9}
                  fill={bookmarked ? "currentColor" : "none"}
                />
              </span>
            </button>

            <button
              type="button"
              data-no-touch-guard
              data-nav-idx="2"
              onclick={() => handleSelectItem(false, () => onReaderSettings?.())}
              aria-label={t.readerSection}
              title={t.readerSection}
              class="nav-morph-item"
              class:is-active={displayActiveIndex === 2}
            >
              <span class="nav-morph-icon">
                <SlidersHorizontal size={19} strokeWidth={1.95} />
              </span>
            </button>

            <button
              type="button"
              data-no-touch-guard
              data-nav-idx="3"
              onclick={() => handleSelectItem(false, () => onOpenExternal?.())}
              aria-label={t.openInBrowserBtn}
              title={t.openInBrowserBtn}
              class="nav-morph-item"
              class:is-active={displayActiveIndex === 3}
            >
              <span class="nav-morph-icon">
                <ExternalLink size={19} strokeWidth={1.95} />
              </span>
            </button>
          {/if}
        </div>
      </nav>
    </div>

    <div bind:this={chevronLayerEl} class="nav-morph-chevron" aria-hidden="true">
      <ChevronUp size={22} strokeWidth={2.5} />
    </div>

    <button
      bind:this={openHitBtnEl}
      type="button"
      data-no-touch-guard
      aria-label="Menu"
      aria-expanded={open}
      onclick={onOpenClick}
      onpointerdown={onOpenPointerDown}
      onpointermove={onOpenPointerMove}
      onpointerup={onOpenPointerUp}
      onpointerleave={releaseOpenPress}
      onpointercancel={releaseOpenPress}
      class="nav-morph-hit"
      style="{isLeftAnchored
        ? `left: ${STAGE_PAD_RB - 5}px;`
        : `right: ${STAGE_PAD_RB - 5}px;`} bottom: {STAGE_PAD_RB - 5}px;"
    ></button>
  </div>
{/if}
<style>
  .nav-morph-backdrop {
    background-color: var(--nav-morph-scrim);
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    touch-action: none;
    border: none;
    padding: 0;
  }

  .nav-morph-stage {
    user-select: none;
    touch-action: manipulation;
  }

  .nav-morph-glass {
    position: absolute;
    inset: 0;
    z-index: 15;
    pointer-events: none;
    will-change: clip-path;
    -webkit-backdrop-filter: blur(var(--nav-morph-blur, 3px)) saturate(1.15);
    backdrop-filter: blur(var(--nav-morph-blur, 3px)) saturate(1.15);
  }

  .nav-morph-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 20;
    overflow: visible;
  }

  .nav-morph-clip {
    position: absolute;
    inset: 0;
    z-index: 25;
    pointer-events: none;
    will-change: clip-path;
  }

  .nav-morph-content {
    position: absolute;
    left: 0;
    top: 0;
    padding: 8px 6px;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    transform-origin: center center;
    will-change: transform, opacity;
    pointer-events: none;
  }

  .nav-morph-list {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    width: 100%;
  }

  .nav-morph-item {
    position: relative;
    z-index: 1;
    width: 42px;
    height: 42px;
    margin: 1px auto;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: none;
    border-radius: 9999px;
    background: transparent;
    color: var(--text);
    cursor: pointer;
    user-select: none;
    transition:
      transform 160ms var(--ease-tactile),
      background-color 140ms ease,
      color 160ms ease;
  }

  .nav-morph-item:active {
    transform: scale3d(0.88, 0.88, 1);
    background-color: var(--accent-soft);
  }

  .nav-morph-item.is-active {
    color: var(--text);
    font-weight: 700;
    background-color: var(--accent-soft);
  }

  .nav-morph-icon {
    display: inline-flex;
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
  }

  .nav-morph-divider {
    height: 1px;
    margin: 7px 10px;
    flex-shrink: 0;
    background-color: var(--divider);
  }

  .nav-morph-chevron {
    position: absolute;
    left: 0;
    top: 0;
    width: 52px;
    height: 52px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text);
    z-index: 30;
    pointer-events: none;
    will-change: transform, opacity;
  }

  .nav-morph-hit {
    position: absolute;
    width: 62px;
    height: 62px;
    border-radius: 50%;
    background: transparent;
    border: none;
    cursor: pointer;
    pointer-events: auto;
    z-index: 40;
    outline: none;
  }
</style>
