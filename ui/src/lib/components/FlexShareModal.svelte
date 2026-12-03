<script lang="ts">
  import {
    AlertTriangle,
    Check,
    CheckCircle2,
    Copy,
    Download,
    Film,
    Image as ImageIcon,
    Palette,
    RefreshCw,
    RotateCcw,
    Share2,
    SlidersHorizontal,
    Sparkles,
    Type,
    Upload,
    X,
  } from "lucide-svelte";
  import { onDestroy, onMount, untrack } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../api";
  import { sanitizeTagList } from "../tagSanitizer";
  import { router } from "../stores/router.svelte";
  import {
    FIXED_DROP_SHADOW_PRESET,
    FLEX_GIF_PRESETS,
    FLEX_STATIC_PRESETS,
    FLEX_TEXT_SCALE_MAX,
    FLEX_TEXT_SCALE_MIN,
    FLEX_TEXT_SCALE_STEP,
    RADIANT_GIF_FRAME_COUNT,
    RADIANT_GIF_FRAME_DELAY_MS,
    allocateGifBinaryEnvelope,
    buildFlexCardFilename,
    buildRadiantPaletteStops,
    canExportRadiantGif,
    clampNumber,
    clampTextScale,
    computeFlexCardLayout,
    computeFlexContrastTheme,
    computePersonalNoteBudget,
    extractCoverPaletteFromRgba,
    formatPersonalNotePreview,
    hasValidAgeRating,
    hexToRgb,
    hsvToHex,
    isReadingCompleted,
    packMediaBinaryEnvelope,
    renderFlexCardToContext,
    resolveFlexCardRenderState,
    resolveFlexCardStrings,
    resolveGifDimensions,
    resolveStaticDimensions,
    rgbToHsv,
    type FlexCardAspectRatio,
    type FlexCardBgMode,
    type FlexCardComposerState,
    type FlexCardDictionary,
    type FlexCardExportFormat,
    type FlexCardGifPreset,
    type FlexCardRenderPayload,
    type FlexCardStaticPreset,
  } from "../flexCard";
  import {
    FLEX_MORPH_SPRING,
    FLEX_TILT_MAX_DEG,
    FLEX_TILT_SPRING,
    FLEX_UNDERLYING_MAX_SCRIM_OPACITY,
    computeChromaticAberration,
    computeFlipMorphTransform,
    computePointerTiltTarget,
    computeSpecularGlare,
    createGyroTiltState,
    formatCardTiltTransformCss,
    shouldAnimateRadiantPreview,
    stepGyroTilt,
    stepSpring,
    type GyroTiltState,
    type RectLike,
    type SpringState,
  } from "../flexCardMotion";
  import { adaptiveOverlay, backdropFade, prefersReducedMotion, pressable } from "../motion";
  import { localizeMangaStatus } from "../i18n";
  import { deviceEnv } from "../stores/deviceEnv.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { FlexWorkerRequest, FlexWorkerResponse } from "../workers/flexCardWorker";
  import LatticeLoader from "./LatticeLoader.svelte";
  import ToggleSwitch from "./ToggleSwitch.svelte";

  let {
    title,
    coverToken = null,
    tags = [],
    totalChapters = 0,
    chaptersRead = 0,
    scanlationGroup = null,
    status = null,
    ageRating = null,
    anchorRect = null,
    anchorRadius = 12,
    open = true,
    onMorphProgress,
    onClosed,
    onClose,
  }: {
    title: string;
    coverToken?: string | null;
    tags?: string[];
    totalChapters?: number;
    chaptersRead?: number;
    scanlationGroup?: string | null;
    status?: string | null;
    ageRating?: string | null;
    anchorRect?: RectLike | DOMRect | null;
    anchorRadius?: number;
    open?: boolean;
    onMorphProgress?: (progress: number) => void;
    onClosed?: () => void;
    onClose: () => void;
  } = $props();

  const ft = $derived(
    resolveFlexCardStrings(
      settingsStore.t as Partial<FlexCardDictionary>,
      settingsStore.value.language
    )
  );
  const ageRatingAvailable = $derived(hasValidAgeRating(ageRating));
  const cleanTags = $derived(sanitizeTagList(tags));
  const cleanStatus = $derived(localizeMangaStatus(status, settingsStore.t));
  const cleanGroup = $derived(scanlationGroup?.trim() ? scanlationGroup.trim() : null);
  const completedReading = $derived(isReadingCompleted(chaptersRead, totalChapters));

  // Composer state
  let aspectRatio = $state<FlexCardAspectRatio>("4:5");
  let bgMode = $state<FlexCardBgMode>("radiant");
  let bgColor = $state<string>("#231942");
  let wheelHue = $state<number>(255);
  let wheelSat = $state<number>(0.62);
  let wheelVal = $state<number>(0.26);
  let textScale = $state<number>(1.0);
  let dropShadowsEnabled = $state<boolean>(true);

  let selectedTags = $state<string[]>([]);
  let showChapterStats = $state<boolean>(true);
  let showStatus = $state<boolean>(true);
  let showScanlationGroup = $state<boolean>(true);
  let showAgeRating = $state<boolean>(true);
  let personalNote = $state<string>("");

  // Cover replacement & framing
  let useCustomCover = $state<boolean>(false);
  let originalCoverBlob = $state<Blob | null>(null);
  let originalCoverBlobUrl = $state<string | null>(null);
  let customCoverFile = $state<File | null>(null);
  let customCoverBlobUrl = $state<string | null>(null);
  let coverLoading = $state<boolean>(false);
  let coverError = $state<boolean>(false);
  let loadedCoverToken = $state<string | null>(null);
  let previewCoverImgEl = $state<HTMLImageElement | null>(null);
  let coverZoom = $state<number>(1.0);
  let coverPanX = $state<number>(0);
  let coverPanY = $state<number>(0);
  let draggingCover = $state<boolean>(false);
  let dragStartX = 0;
  let dragStartY = 0;
  let dragOriginPanX = 0;
  let dragOriginPanY = 0;
  let coverBoxEl = $state<HTMLDivElement | null>(null);
  let fileInputEl = $state<HTMLInputElement | null>(null);

  // Palette & Color Wheel
  let coverSwatches = $state<string[]>(["#231942", "#1e293b", "#3b1d36", "#0f3443", "#f1f5f9"]);
  let wheelCanvasEl = $state<HTMLCanvasElement | null>(null);
  let draggingWheel = $state<boolean>(false);

  // Export controls
  let exportFormat = $state<FlexCardExportFormat>("png");
  let staticPreset = $state<FlexCardStaticPreset>("1080p");
  let gifPreset = $state<FlexCardGifPreset>("480p");
  let exportingAction = $state<"save" | "copy" | "share" | null>(null);
  let exportStatusLabel = $state<string>("");
  let viewportWidth = $state<number>(typeof window !== "undefined" ? window.innerWidth : 412);

  // Active Worker & request tracking (strictly terminated on heavy export, idle timeout, error, or close)
  const WORKER_IDLE_TIMEOUT_MS = 5000;
  let activeWorker: Worker | null = null;
  let workerSeq = 0;
  let workerIdleTimer: number | null = null;
  let pendingWorkerCancel: ((reason: string) => void) | null = null;
  let coverFetchAbort: AbortController | null = null;
  let resizeMeasureRaf: number | null = null;
  let destroyed = false;

  // Phase 4.2 & 4.3 Motion DOM refs & reactive gates (direct GPU compositor writes during rAF)
  let modalBackdropEl = $state<HTMLDivElement | null>(null);
  let modalSheetEl = $state<HTMLDivElement | null>(null);
  let controlsPaneEl = $state<HTMLDivElement | null>(null);
  let cardSurfaceEl = $state<HTMLDivElement | null>(null);
  let glareOverlayEl = $state<HTMLDivElement | null>(null);
  let edgeRedEl = $state<HTMLDivElement | null>(null);
  let edgeCyanEl = $state<HTMLDivElement | null>(null);
  let titleRedEl = $state<HTMLSpanElement | null>(null);
  let titleCyanEl = $state<HTMLSpanElement | null>(null);

  let internalClosing = $state<boolean>(false);
  let reducedMotion = $state<boolean>(prefersReducedMotion());
  let pageVisible = $state<boolean>(typeof document === "undefined" ? true : !document.hidden);

  const effectiveOpen = $derived(open && !internalClosing);
  const tiltAllowed = $derived(
    effectiveOpen && !reducedMotion && !draggingCover && exportingAction === null
  );

  // Real spring-physics FLIP morph state (non-reactive for zero Svelte overhead at 60–120fps)
  let morphSpring: SpringState = { value: 0, velocity: 0 };
  let morphTarget = 1;
  let morphRafId: number | null = null;
  let morphLastTime = 0;
  let morphMounted = false;
  let measuredTargetRect: RectLike | null = null;
  let measuredTargetRadius = 16;
  let closedNotified = false;

  // 3D Tilt + Specular Glare + RGB Chromatic Aberration state (non-reactive for 60–120fps)
  let tiltSpringX: SpringState = { value: 0, velocity: 0 };
  let tiltSpringY: SpringState = { value: 0, velocity: 0 };
  let tiltTargetX = 0;
  let tiltTargetY = 0;
  let tiltRafId: number | null = null;
  let tiltLastTime = 0;
  let gyroState: GyroTiltState = createGyroTiltState();
  let gyroLastTime = 0;
  let gyroPermissionPrompted = false;
  let gyroListenerAttached = false;
  let pointerHoveringCard = false;

  // Derived visual state
  const radiantStops = $derived(buildRadiantPaletteStops(bgColor));
  const contrast = $derived(computeFlexContrastTheme(bgMode, bgColor));
  const gifAllowed = $derived(canExportRadiantGif(bgMode));
  const effectiveExportFormat = $derived<FlexCardExportFormat>(
    gifAllowed ? exportFormat : "png"
  );
  const isGifPreview = $derived(effectiveExportFormat === "gif");
  const radiantMotionActive = $derived(
    shouldAnimateRadiantPreview({
      bgMode,
      isOpen: effectiveOpen,
      isExporting: exportingAction !== null,
      reducedMotion,
      pageVisible,
    })
  );

  const activeCoverUrl = $derived(
    useCustomCover && customCoverBlobUrl
      ? customCoverBlobUrl
      : (originalCoverBlobUrl ?? (coverToken && !coverError ? imgProxyUrl(coverToken) : null))
  );
  const activeCoverBlob = $derived<Blob | null>(
    useCustomCover && customCoverFile ? customCoverFile : originalCoverBlob
  );

  // Dynamic personal note character budget (150-200) & non-destructive overflow calculation
  const noteBudget = $derived(
    computePersonalNoteBudget({
      aspectRatio,
      textScale,
      titleLength: Array.from(title.trim()).length,
      selectedTagCount: selectedTags.length,
      showChapterStats,
      showStatus,
      hasStatus: cleanStatus !== null,
      showScanlationGroup,
      hasScanlationGroup: cleanGroup !== null,
      showAgeRating: ageRatingAvailable && showAgeRating,
      hasAgeRating: ageRatingAvailable,
    })
  );
  const notePreview = $derived(formatPersonalNotePreview(personalNote, noteBudget));

  // Preview logical geometry (scales cleanly for narrow 340-412px phones while preserving exact ratio)
  const previewBaseWidth = $derived(
    Math.min(aspectRatio === "9:16" ? 264 : 300, Math.max(210, viewportWidth - 48))
  );
  const previewBaseHeight = $derived(
    Math.round(previewBaseWidth * (aspectRatio === "9:16" ? 16 / 9 : 5 / 4))
  );
  const previewLayout = $derived(
    computeFlexCardLayout(
      previewBaseWidth,
      previewBaseHeight,
      aspectRatio,
      textScale,
      isGifPreview
    )
  );

  const cardBackgroundCss = $derived(() => {
    if (bgMode === "solid") {
      return bgColor;
    }
    return `linear-gradient(148deg, ${radiantStops.primary} 0%, ${radiantStops.secondary} 52%, ${radiantStops.tertiary} 100%)`;
  });

  const coverShadowCss = $derived(
    dropShadowsEnabled
      ? `0 ${Math.round(previewBaseWidth * FIXED_DROP_SHADOW_PRESET.coverOffsetYRatio)}px ${Math.round(previewBaseWidth * FIXED_DROP_SHADOW_PRESET.coverBlurRatio)}px ${FIXED_DROP_SHADOW_PRESET.coverColor}`
      : "none"
  );
  const elementShadowCss = $derived(
    dropShadowsEnabled
      ? `0 ${Math.round(previewBaseWidth * FIXED_DROP_SHADOW_PRESET.elementOffsetYRatio)}px ${Math.round(previewBaseWidth * FIXED_DROP_SHADOW_PRESET.elementBlurRatio)}px ${FIXED_DROP_SHADOW_PRESET.elementColor}`
      : "none"
  );
  const textShadowCss = $derived(
    dropShadowsEnabled
      ? `0 ${Math.max(1, Math.round(previewBaseWidth * FIXED_DROP_SHADOW_PRESET.textOffsetYRatio))}px ${Math.round(previewBaseWidth * FIXED_DROP_SHADOW_PRESET.textBlurRatio)}px ${contrast.isLightBackground ? FIXED_DROP_SHADOW_PRESET.textColorLightBg : FIXED_DROP_SHADOW_PRESET.textColorDarkBg}`
      : "none"
  );

  const coverImgTransformCss = $derived(() => {
    const z = clampNumber(coverZoom, 1, 2.5);
    const maxShiftPct = ((z - 1) / (2 * z)) * 100;
    const tx = coverPanX * maxShiftPct;
    const ty = coverPanY * maxShiftPct;
    return `scale(${z.toFixed(3)}) translate3d(${tx.toFixed(2)}%, ${ty.toFixed(2)}%, 0)`;
  });

  // Ensure Solid mode immediately disables GIF export mode
  $effect(() => {
    if (!gifAllowed && exportFormat === "gif") {
      exportFormat = "png";
    }
  });

  function syncWheelFromHex(hex: string) {
    bgColor = hex;
    const rgb = hexToRgb(hex);
    const hsv = rgbToHsv(rgb.r, rgb.g, rgb.b);
    wheelHue = hsv.h;
    wheelSat = hsv.s;
    wheelVal = Math.max(0.08, hsv.v);
  }

  function applyHsv(h: number, s: number, v: number) {
    wheelHue = ((h % 360) + 360) % 360;
    wheelSat = clampNumber(s, 0, 1);
    wheelVal = clampNumber(v, 0.08, 1);
    bgColor = hsvToHex(wheelHue, wheelSat, wheelVal);
  }

  function drawColorWheel(canvas: HTMLCanvasElement, valueBrightness: number) {
    const size = 148;
    const dpr = Math.min(2, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1);
    const px = Math.round(size * dpr);
    if (canvas.width !== px || canvas.height !== px) {
      canvas.width = px;
      canvas.height = px;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const img = ctx.createImageData(px, px);
    const data = img.data;
    const half = px / 2;
    const radius = half - 1;

    for (let y = 0; y < px; y += 1) {
      for (let x = 0; x < px; x += 1) {
        const dx = x - half;
        const dy = y - half;
        const dist = Math.hypot(dx, dy);
        const off = (y * px + x) * 4;
        if (dist > radius) {
          data[off + 3] = 0;
          continue;
        }
        const sat = Math.min(1, dist / radius);
        let hue = (Math.atan2(dy, dx) * 180) / Math.PI;
        if (hue < 0) hue += 360;

        const c = valueBrightness * sat;
        const m = valueBrightness - c;
        const xComp = c * (1 - Math.abs(((hue / 60) % 2) - 1));
        let r = 0;
        let g = 0;
        let b = 0;
        if (hue < 60) [r, g, b] = [c, xComp, 0];
        else if (hue < 120) [r, g, b] = [xComp, c, 0];
        else if (hue < 180) [r, g, b] = [0, c, xComp];
        else if (hue < 240) [r, g, b] = [0, xComp, c];
        else if (hue < 300) [r, g, b] = [xComp, 0, c];
        else [r, g, b] = [c, 0, xComp];

        const edgeAlpha = dist > radius - 1.2 ? Math.max(0, (radius - dist) / 1.2) : 1;
        data[off] = Math.round((r + m) * 255);
        data[off + 1] = Math.round((g + m) * 255);
        data[off + 2] = Math.round((b + m) * 255);
        data[off + 3] = Math.round(edgeAlpha * 255);
      }
    }
    ctx.putImageData(img, 0, 0);
  }

  $effect(() => {
    if (wheelCanvasEl) {
      drawColorWheel(wheelCanvasEl, wheelVal);
    }
  });

  function updateColorFromWheelPointer(e: PointerEvent) {
    if (!wheelCanvasEl) return;
    const rect = wheelCanvasEl.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const radius = Math.max(1, rect.width / 2);
    const dx = e.clientX - cx;
    const dy = e.clientY - cy;
    const sat = clampNumber(Math.hypot(dx, dy) / radius, 0, 1);
    let hue = (Math.atan2(dy, dx) * 180) / Math.PI;
    if (hue < 0) hue += 360;
    applyHsv(hue, sat, wheelVal);
  }

  async function extractPaletteFromBlob(blob: Blob, autoApplyFirst: boolean) {
    let bitmap: ImageBitmap | null = null;
    let scratch: HTMLCanvasElement | null = null;
    try {
      bitmap = await createImageBitmap(blob);
      if (destroyed) return;
      const sampleSize = 48;
      scratch = document.createElement("canvas");
      scratch.width = sampleSize;
      scratch.height = sampleSize;
      const ctx = scratch.getContext("2d", { willReadFrequently: true });
      if (!ctx) return;
      ctx.drawImage(bitmap, 0, 0, sampleSize, sampleSize);
      const data = ctx.getImageData(0, 0, sampleSize, sampleSize).data;
      const extracted = extractCoverPaletteFromRgba(data, sampleSize, sampleSize, 6);
      if (destroyed) return;
      coverSwatches = extracted;
      if (autoApplyFirst && extracted.length > 0) {
        syncWheelFromHex(extracted[0]);
      }
    } catch {
      // Keep default swatches on decode failure.
    } finally {
      if (bitmap) {
        try {
          bitmap.close();
        } catch {
          // Ignore.
        }
      }
      if (scratch) {
        scratch.width = 0;
        scratch.height = 0;
        scratch = null;
      }
    }
  }

  function abortCoverFetch() {
    if (coverFetchAbort) {
      coverFetchAbort.abort();
      coverFetchAbort = null;
    }
  }

  async function captureImgElementBlob(img: HTMLImageElement | null): Promise<Blob | null> {
    if (!img || !img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) {
      return null;
    }
    let canvas: HTMLCanvasElement | null = null;
    try {
      canvas = document.createElement("canvas");
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      const ctx = canvas.getContext("2d");
      if (!ctx) return null;
      ctx.drawImage(img, 0, 0);
      return await new Promise<Blob | null>((resolve) => canvas?.toBlob(resolve, "image/png"));
    } catch {
      return null;
    } finally {
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
        canvas = null;
      }
    }
  }

  async function loadOriginalCover(token: string) {
    abortCoverFetch();
    const controller = new AbortController();
    coverFetchAbort = controller;
    coverLoading = true;
    coverError = false;
    loadedCoverToken = token;
    try {
      let res = await fetch(imgProxyUrl(token, false, { full: true }), {
        signal: controller.signal,
      }).catch(() => null);
      if (destroyed || controller.signal.aborted) return;
      if (!res || !res.ok) {
        res = await fetch(imgProxyUrl(token), { signal: controller.signal }).catch(() => null);
      }
      if (destroyed || controller.signal.aborted) return;

      let blob: Blob | null = null;
      if (res && res.ok) {
        const fetched = await res.blob().catch(() => null);
        if (fetched && fetched.size > 0) {
          blob = fetched;
        }
      }
      if (destroyed || controller.signal.aborted) return;

      if (!blob) {
        blob = await captureImgElementBlob(previewCoverImgEl);
      }
      if (destroyed || controller.signal.aborted) return;

      if (!blob || blob.size === 0) {
        if (!previewCoverImgEl?.complete || !previewCoverImgEl?.naturalWidth) {
          coverError = true;
        }
        return;
      }

      if (originalCoverBlobUrl) {
        URL.revokeObjectURL(originalCoverBlobUrl);
      }
      originalCoverBlob = blob;
      originalCoverBlobUrl = URL.createObjectURL(blob);
      coverError = false;
      await extractPaletteFromBlob(blob, true);
    } finally {
      if (coverFetchAbort === controller) {
        coverFetchAbort = null;
      }
      if (!destroyed) {
        coverLoading = false;
      }
    }
  }

  $effect(() => {
    const tok = coverToken;
    untrack(() => {
      if (tok && tok !== loadedCoverToken && !destroyed) {
        void loadOriginalCover(tok);
      }
    });
  });

  function handleCustomCoverPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;

    if (customCoverBlobUrl) {
      URL.revokeObjectURL(customCoverBlobUrl);
    }
    customCoverFile = file;
    customCoverBlobUrl = URL.createObjectURL(file);
    useCustomCover = true;
    coverZoom = 1;
    coverPanX = 0;
    coverPanY = 0;
    void extractPaletteFromBlob(file, false);
  }

  function resetCoverFraming() {
    coverZoom = 1;
    coverPanX = 0;
    coverPanY = 0;
  }

  function toggleTag(tag: string) {
    if (selectedTags.includes(tag)) {
      selectedTags = selectedTags.filter((item) => item !== tag);
    } else if (selectedTags.length < 8) {
      selectedTags = [...selectedTags, tag];
    }
  }

  function onCoverPointerDown(e: PointerEvent) {
    if (!activeCoverUrl || !coverBoxEl) return;
    draggingCover = true;
    pointerHoveringCard = false;
    setTiltTarget(0, 0);
    dragStartX = e.clientX;
    dragStartY = e.clientY;
    dragOriginPanX = coverPanX;
    dragOriginPanY = coverPanY;
    coverBoxEl.setPointerCapture(e.pointerId);
  }

  function onCoverPointerMove(e: PointerEvent) {
    if (!draggingCover || !coverBoxEl) return;
    const rect = coverBoxEl.getBoundingClientRect();
    const dx = (e.clientX - dragStartX) / Math.max(40, rect.width * 0.5);
    const dy = (e.clientY - dragStartY) / Math.max(40, rect.height * 0.5);
    coverPanX = clampNumber(dragOriginPanX + dx, -1, 1);
    coverPanY = clampNumber(dragOriginPanY + dy, -1, 1);
  }

  function onCoverPointerUp(e: PointerEvent) {
    if (!draggingCover) return;
    draggingCover = false;
    gyroState = createGyroTiltState();
    gyroLastTime = 0;
    try {
      coverBoxEl?.releasePointerCapture(e.pointerId);
    } catch {
      // Ignore if pointer already released.
    }
  }

  function buildComposerState(): FlexCardComposerState {
    return {
      title,
      aspectRatio,
      bgMode,
      bgColor,
      textScale,
      dropShadowsEnabled,
      selectedTags,
      totalChapters,
      chaptersRead,
      showChapterStats,
      status: cleanStatus,
      showStatus,
      scanlationGroup: cleanGroup,
      showScanlationGroup,
      ageRating: ageRatingAvailable ? ageRating : null,
      showAgeRating: ageRatingAvailable && showAgeRating,
      personalNote,
      showPersonalNote: personalNote.trim().length > 0,
      coverTransform: {
        zoom: coverZoom,
        panX: coverPanX,
        panY: coverPanY,
      },
    };
  }

  function closeBitmapSafely(bitmap: ImageBitmap | null) {
    if (!bitmap) return;
    try {
      bitmap.close();
    } catch {
      // Ignore already-closed ImageBitmap.
    }
  }

  function clearWorkerIdleTimer() {
    if (workerIdleTimer !== null) {
      window.clearTimeout(workerIdleTimer);
      workerIdleTimer = null;
    }
  }

  function scheduleIdleWorkerTermination() {
    clearWorkerIdleTimer();
    if (!activeWorker || destroyed) return;
    workerIdleTimer = window.setTimeout(() => {
      workerIdleTimer = null;
      if (exportingAction === null) {
        terminateActiveWorker();
      }
    }, WORKER_IDLE_TIMEOUT_MS);
  }

  function getOrCreateWorker(): Worker | null {
    clearWorkerIdleTimer();
    if (typeof Worker === "undefined" || typeof OffscreenCanvas === "undefined") {
      return null;
    }
    if (!activeWorker) {
      try {
        activeWorker = new Worker(
          new URL("../workers/flexCardWorker.ts", import.meta.url),
          { type: "module" }
        );
      } catch {
        return null;
      }
    }
    return activeWorker;
  }

  function terminateActiveWorker(reason = "Flex Card export cancelled") {
    clearWorkerIdleTimer();
    if (pendingWorkerCancel) {
      const cancelPending = pendingWorkerCancel;
      pendingWorkerCancel = null;
      cancelPending(reason);
    }
    if (activeWorker) {
      try {
        activeWorker.terminate();
      } catch {
        // Ignore.
      }
      activeWorker = null;
    }
  }

  async function runWorkerRender(
    kind: "render-static" | "render-gif-frames",
    payload: FlexCardRenderPayload,
    coverBlob: Blob | null
  ): Promise<FlexWorkerResponse> {
    if (destroyed || !effectiveOpen) {
      throw new Error("Flex Card export cancelled");
    }

    const worker = getOrCreateWorker();
    if (!worker) {
      return runMainThreadFallback(kind, payload, coverBlob);
    }

    let coverBytes: ArrayBuffer | null = null;
    try {
      if (coverBlob) {
        coverBytes = await coverBlob.arrayBuffer();
      }
      if (destroyed || !effectiveOpen) {
        coverBytes = null;
        throw new Error("Flex Card export cancelled");
      }

      const id = ++workerSeq;
      const transfer: Transferable[] = coverBytes ? [coverBytes] : [];
      const req: FlexWorkerRequest =
        kind === "render-static"
          ? {
              id,
              kind,
              payload,
              coverBytes,
              coverMimeType: coverBlob?.type || null,
            }
          : {
              id,
              kind,
              payload,
              coverBytes,
              coverMimeType: coverBlob?.type || null,
              frameCount: RADIANT_GIF_FRAME_COUNT,
              delayMs: RADIANT_GIF_FRAME_DELAY_MS,
            };

      // Release main-thread reference immediately; ownership transfers zero-copy to worker.
      coverBytes = null;

      return await new Promise<FlexWorkerResponse>((resolve, reject) => {
        let settled = false;
        const cleanup = () => {
          worker.removeEventListener("message", onMsg);
          worker.removeEventListener("error", onErr);
          worker.removeEventListener("messageerror", onMsgErr);
          if (pendingWorkerCancel === cancelRequest) {
            pendingWorkerCancel = null;
          }
        };
        const onMsg = (ev: MessageEvent<FlexWorkerResponse>) => {
          if (settled || ev.data.id !== id) return;
          settled = true;
          cleanup();
          resolve(ev.data);
        };
        const onErr = (ev: ErrorEvent) => {
          if (settled) return;
          settled = true;
          cleanup();
          reject(new Error(ev.message || "Flex Card worker crashed"));
        };
        const onMsgErr = () => {
          if (settled) return;
          settled = true;
          cleanup();
          reject(new Error("Flex Card worker message deserialization failed"));
        };
        const cancelRequest = (reason: string) => {
          if (settled) return;
          settled = true;
          cleanup();
          reject(new Error(reason));
        };

        pendingWorkerCancel = cancelRequest;
        worker.addEventListener("message", onMsg);
        worker.addEventListener("error", onErr);
        worker.addEventListener("messageerror", onMsgErr);
        worker.postMessage(req, transfer);
      });
    } catch (err) {
      coverBytes = null;
      terminateActiveWorker();
      if (destroyed || !effectiveOpen) {
        throw err instanceof Error ? err : new Error("Flex Card export cancelled");
      }
      return runMainThreadFallback(kind, payload, coverBlob);
    }
  }

  async function runMainThreadFallback(
    kind: "render-static" | "render-gif-frames",
    payload: FlexCardRenderPayload,
    coverBlob: Blob | null
  ): Promise<FlexWorkerResponse> {
    let bitmap: ImageBitmap | null = null;
    let canvas: HTMLCanvasElement | null = null;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      if (destroyed || !effectiveOpen) {
        return { id: 0, ok: false, error: "Flex Card export cancelled" };
      }
      if (coverBlob) {
        bitmap = await createImageBitmap(coverBlob);
      }
      if (destroyed || !effectiveOpen) {
        return { id: 0, ok: false, error: "Flex Card export cancelled" };
      }
      canvas = document.createElement("canvas");
      canvas.width = payload.width;
      canvas.height = payload.height;
      ctx = canvas.getContext("2d", { willReadFrequently: kind === "render-gif-frames" });
      if (!ctx) {
        return { id: 0, ok: false, error: "Canvas 2D context unavailable" };
      }

      if (kind === "render-static") {
        renderFlexCardToContext(ctx, bitmap, payload, 0);
        // Release decoded cover bitmap before PNG encoding to minimize peak RAM.
        closeBitmapSafely(bitmap);
        bitmap = null;

        let pngBlob: Blob | null = await new Promise<Blob | null>((resolve) =>
          canvas?.toBlob(resolve, "image/png")
        );
        // Zero-size fallback canvas immediately BEFORE allocating the output PNG ArrayBuffer.
        ctx = null;
        canvas.width = 0;
        canvas.height = 0;
        canvas = null;

        if (!pngBlob) {
          return { id: 0, ok: false, error: "Failed to encode static PNG canvas" };
        }
        const pngBuffer = await pngBlob.arrayBuffer();
        pngBlob = null;
        return { id: 0, ok: true, kind: "render-static", pngBuffer };
      }

      const frameCount = RADIANT_GIF_FRAME_COUNT;
      const delayMs = RADIANT_GIF_FRAME_DELAY_MS;
      let allocated: ReturnType<typeof allocateGifBinaryEnvelope> | null =
        allocateGifBinaryEnvelope(payload.width, payload.height, frameCount, delayMs);

      for (let i = 0; i < frameCount; i += 1) {
        const phase = (i / frameCount) * Math.PI * 2;
        renderFlexCardToContext(ctx, bitmap, payload, phase);
        const imgData = ctx.getImageData(0, 0, payload.width, payload.height);
        allocated.envelope.set(imgData.data, allocated.frameOffset + i * allocated.frameByteLen);
      }

      closeBitmapSafely(bitmap);
      bitmap = null;
      ctx = null;
      canvas.width = 0;
      canvas.height = 0;
      canvas = null;

      const packedGifEnvelope = allocated.buffer;
      allocated = null;
      return {
        id: 0,
        ok: true,
        kind: "render-gif-frames",
        packedGifEnvelope,
        frameCount,
        delayMs,
      };
    } catch (err) {
      return {
        id: 0,
        ok: false,
        error: err instanceof Error ? err.message : String(err),
      };
    } finally {
      closeBitmapSafely(bitmap);
      bitmap = null;
      ctx = null;
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
        canvas = null;
      }
    }
  }

  async function renderSelectedMediaBytes(): Promise<{
    bytes: Uint8Array;
    mimeType: "image/png" | "image/gif";
    fileName: string;
    isHeavyExport: boolean;
  }> {
    if (!useCustomCover && !originalCoverBlob && coverToken) {
      await loadOriginalCover(coverToken);
    }
    const exportCoverBlob: Blob | null =
      useCustomCover && customCoverFile
        ? customCoverFile
        : (originalCoverBlob ?? (await captureImgElementBlob(previewCoverImgEl)));

    const composer = buildComposerState();
    const labels = {
      chaptersShort: ft.flexCardChaptersUnit,
      completedBadge: ft.flexCardCompletedShort,
      ageRatingPrefix: settingsStore.t.mangaAgeRatingLabel,
    };

    if (effectiveExportFormat === "gif") {
      exportStatusLabel = ft.flexCardExportingGif;
      const resolved = resolveFlexCardRenderState(composer, "radiant_gif");
      const dims = resolveGifDimensions(aspectRatio, gifPreset);
      const payload: FlexCardRenderPayload = {
        resolved,
        width: dims.width,
        height: dims.height,
        labels,
      };
      let workerRes: FlexWorkerResponse | null = await runWorkerRender(
        "render-gif-frames",
        payload,
        exportCoverBlob
      );
      if (!workerRes.ok || workerRes.kind !== "render-gif-frames") {
        const message = workerRes.ok ? "Unexpected worker reply" : workerRes.error;
        workerRes = null;
        throw new Error(message);
      }

      let packedEnvelope: Uint8Array | null = new Uint8Array(workerRes.packedGifEnvelope);
      workerRes = null; // Drop worker reply reference before IPC transfer.
      try {
        if (destroyed || !effectiveOpen) {
          throw new Error("Flex Card export cancelled");
        }
        const encodedBuf = await api.exportFlexCardGif(packedEnvelope);
        return {
          bytes: new Uint8Array(encodedBuf),
          mimeType: "image/gif",
          fileName: buildFlexCardFilename(title, "gif"),
          isHeavyExport: true,
        };
      } finally {
        packedEnvelope = null;
      }
    }

    exportStatusLabel = ft.flexCardExportingStatic;
    const resolved = resolveFlexCardRenderState(composer, "static");
    const dims = resolveStaticDimensions(aspectRatio, staticPreset);
    const isHeavyStatic = staticPreset === "2K" || staticPreset === "4K";
    const payload: FlexCardRenderPayload = {
      resolved,
      width: dims.width,
      height: dims.height,
      labels,
    };
    let workerRes: FlexWorkerResponse | null = await runWorkerRender(
      "render-static",
      payload,
      exportCoverBlob
    );
    if (!workerRes.ok || workerRes.kind !== "render-static") {
      const message = workerRes.ok ? "Unexpected worker reply" : workerRes.error;
      workerRes = null;
      throw new Error(message);
    }
    const pngBytes = new Uint8Array(workerRes.pngBuffer);
    workerRes = null;
    return {
      bytes: pngBytes,
      mimeType: "image/png",
      fileName: buildFlexCardFilename(title, "png"),
      isHeavyExport: isHeavyStatic,
    };
  }

  async function handleExportAction(action: "save" | "copy" | "share") {
    if (exportingAction !== null || destroyed || !effectiveOpen) return;
    exportingAction = action;
    let mediaBytes: Uint8Array | null = null;
    let envelope: Uint8Array | null = null;
    let shouldTerminateWorkerNow = false;
    try {
      const { bytes, mimeType, fileName, isHeavyExport } = await renderSelectedMediaBytes();
      mediaBytes = bytes;
      shouldTerminateWorkerNow = isHeavyExport;

      if (destroyed || !effectiveOpen) {
        shouldTerminateWorkerNow = true;
        return;
      }

      // Desktop/Web Share API attempt before packing binary IPC envelope
      if (action === "share" && !deviceEnv.isAndroid) {
        if (typeof navigator !== "undefined" && typeof navigator.share === "function") {
          const shareCopy = new Uint8Array(mediaBytes);
          const shareFile = new File([shareCopy], fileName, { type: mimeType });
          const shareData: ShareData = { files: [shareFile], title };
          const canNativeWebShare =
            typeof navigator.canShare === "function" ? navigator.canShare(shareData) : false;
          if (canNativeWebShare) {
            if (shouldTerminateWorkerNow) {
              terminateActiveWorker();
            }
            try {
              await navigator.share(shareData);
              if (!destroyed) {
                toasts.push(ft.flexCardSharedToast, "success", 2400);
              }
              return;
            } catch (shareErr) {
              if (shareErr instanceof DOMException && shareErr.name === "AbortError") {
                return;
              }
              // Fall through to native clipboard fallback below.
            }
          }
        }
      }

      envelope = packMediaBinaryEnvelope(fileName, mimeType, mediaBytes);
      mediaBytes = null; // Drop raw bytes immediately before IPC handoff.

      // Reclaim heavy 2K/4K/GIF worker heap before waiting on native save dialog or clipboard I/O.
      if (shouldTerminateWorkerNow) {
        terminateActiveWorker();
      }

      if (action === "save") {
        const res = await api.saveFlexCardMedia(envelope);
        envelope = null;
        if (!destroyed && !res.cancelled && res.saved) {
          toasts.push(ft.flexCardSavedToast(res.fileName), "success", 2800);
        }
      } else if (action === "share") {
        const res = await api.shareFlexCardMedia(envelope);
        envelope = null;
        if (!destroyed && res.shared) {
          toasts.push(
            res.mode === "desktop_clipboard" ? ft.flexCardCopiedToast : ft.flexCardSharedToast,
            "success",
            2400
          );
        }
      } else {
        const res = await api.copyFlexCardToClipboard(envelope);
        envelope = null;
        if (!destroyed && res.copied) {
          toasts.push(ft.flexCardCopiedToast, "success", 2400);
        }
      }
    } catch (err) {
      shouldTerminateWorkerNow = true;
      if (!destroyed && effectiveOpen) {
        const formatted = formatAppError(err, settingsStore.value.language);
        toasts.push(formatted.detail || ft.flexCardExportErrorToast, "error", 3600);
      }
    } finally {
      mediaBytes = null;
      envelope = null;
      if (!destroyed) {
        exportingAction = null;
        exportStatusLabel = "";
      }
      if (shouldTerminateWorkerNow || destroyed || !effectiveOpen) {
        terminateActiveWorker();
      } else {
        scheduleIdleWorkerTermination();
      }
    }
  }

  function cancelMorphRaf() {
    if (morphRafId !== null) {
      cancelAnimationFrame(morphRafId);
      morphRafId = null;
    }
  }

  function cancelTiltRaf() {
    if (tiltRafId !== null) {
      cancelAnimationFrame(tiltRafId);
      tiltRafId = null;
    }
  }

  function clearTiltLayerWillChange() {
    if (cardSurfaceEl) cardSurfaceEl.style.willChange = "";
    if (glareOverlayEl) glareOverlayEl.style.willChange = "";
    if (edgeRedEl) edgeRedEl.style.willChange = "";
    if (edgeCyanEl) edgeCyanEl.style.willChange = "";
    if (titleRedEl) titleRedEl.style.willChange = "";
    if (titleCyanEl) titleCyanEl.style.willChange = "";
  }

  function applyTiltFrame(rx: number, ry: number, resting: boolean) {
    const isFlat = Math.abs(rx) < 0.02 && Math.abs(ry) < 0.02;

    if (cardSurfaceEl) {
      if (resting && isFlat) {
        cardSurfaceEl.style.transform = "";
        cardSurfaceEl.style.willChange = "";
      } else {
        cardSurfaceEl.style.willChange = "transform";
        cardSurfaceEl.style.transform = formatCardTiltTransformCss(rx, ry);
      }
    }

    const glare = computeSpecularGlare(rx, ry, FLEX_TILT_MAX_DEG, contrast.isLightBackground);
    if (glareOverlayEl) {
      if (resting && glare.opacity <= 0.001) {
        glareOverlayEl.style.opacity = "0";
        glareOverlayEl.style.transform = "translate3d(0%, 0%, 0)";
        glareOverlayEl.style.willChange = "";
      } else {
        glareOverlayEl.style.willChange = "transform, opacity";
        glareOverlayEl.style.transform = glare.transformCss;
        glareOverlayEl.style.opacity = glare.opacity.toFixed(4);
      }
    }

    const ca = computeChromaticAberration(rx, ry, FLEX_TILT_MAX_DEG);
    if (edgeRedEl && edgeCyanEl) {
      if (resting && ca.edgeOpacity <= 0.001) {
        edgeRedEl.style.opacity = "0";
        edgeRedEl.style.transform = "translate3d(0px, 0px, 0)";
        edgeRedEl.style.willChange = "";
        edgeCyanEl.style.opacity = "0";
        edgeCyanEl.style.transform = "translate3d(0px, 0px, 0)";
        edgeCyanEl.style.willChange = "";
      } else {
        edgeRedEl.style.willChange = "transform, opacity";
        edgeRedEl.style.transform = ca.edgeRedTransformCss;
        edgeRedEl.style.opacity = ca.edgeOpacity.toFixed(4);
        edgeCyanEl.style.willChange = "transform, opacity";
        edgeCyanEl.style.transform = ca.edgeCyanTransformCss;
        edgeCyanEl.style.opacity = ca.edgeOpacity.toFixed(4);
      }
    }

    if (titleRedEl && titleCyanEl) {
      if (resting && ca.titleOpacity <= 0.001) {
        titleRedEl.style.opacity = "0";
        titleRedEl.style.transform = "translate3d(0px, 0px, 0)";
        titleRedEl.style.willChange = "";
        titleCyanEl.style.opacity = "0";
        titleCyanEl.style.transform = "translate3d(0px, 0px, 0)";
        titleCyanEl.style.willChange = "";
      } else {
        titleRedEl.style.willChange = "transform, opacity";
        titleRedEl.style.transform = ca.titleRedTransformCss;
        titleRedEl.style.opacity = ca.titleOpacity.toFixed(4);
        titleCyanEl.style.willChange = "transform, opacity";
        titleCyanEl.style.transform = ca.titleCyanTransformCss;
        titleCyanEl.style.opacity = ca.titleOpacity.toFixed(4);
      }
    }
  }

  function tickTilt(now: number) {
    tiltRafId = null;
    if (destroyed) return;
    const dt = tiltLastTime > 0 ? Math.max(0, (now - tiltLastTime) / 1000) : 1 / 60;
    tiltLastTime = now;

    const nextX = stepSpring(
      tiltSpringX,
      tiltTargetX,
      dt,
      FLEX_TILT_SPRING.stiffness,
      FLEX_TILT_SPRING.damping,
      FLEX_TILT_SPRING.precision,
      FLEX_TILT_SPRING.velocityPrecision
    );
    const nextY = stepSpring(
      tiltSpringY,
      tiltTargetY,
      dt,
      FLEX_TILT_SPRING.stiffness,
      FLEX_TILT_SPRING.damping,
      FLEX_TILT_SPRING.precision,
      FLEX_TILT_SPRING.velocityPrecision
    );

    tiltSpringX = { value: nextX.value, velocity: nextX.velocity };
    tiltSpringY = { value: nextY.value, velocity: nextY.velocity };

    const settled = nextX.settled && nextY.settled;
    applyTiltFrame(nextX.value, nextY.value, settled);

    if (!settled) {
      tiltRafId = requestAnimationFrame(tickTilt);
    } else {
      tiltLastTime = 0;
    }
  }

  function setTiltTarget(rx: number, ry: number, immediate = false) {
    tiltTargetX = clampNumber(rx, -FLEX_TILT_MAX_DEG, FLEX_TILT_MAX_DEG);
    tiltTargetY = clampNumber(ry, -FLEX_TILT_MAX_DEG, FLEX_TILT_MAX_DEG);
    if (immediate || reducedMotion) {
      cancelTiltRaf();
      tiltSpringX = { value: tiltTargetX, velocity: 0 };
      tiltSpringY = { value: tiltTargetY, velocity: 0 };
      tiltLastTime = 0;
      applyTiltFrame(tiltTargetX, tiltTargetY, true);
      return;
    }
    if (tiltRafId === null) {
      tiltLastTime = performance.now();
      tiltRafId = requestAnimationFrame(tickTilt);
    }
  }

  function onCardPointerEnter(e: PointerEvent) {
    if (!tiltAllowed || draggingCover || e.pointerType === "touch" || !cardSurfaceEl) return;
    pointerHoveringCard = true;
    const next = computePointerTiltTarget(
      e.clientX,
      e.clientY,
      cardSurfaceEl.getBoundingClientRect(),
      FLEX_TILT_MAX_DEG
    );
    setTiltTarget(next.rotateX, next.rotateY);
  }

  function onCardPointerMove(e: PointerEvent) {
    if (!tiltAllowed || draggingCover || e.pointerType === "touch" || !cardSurfaceEl) return;
    pointerHoveringCard = true;
    const next = computePointerTiltTarget(
      e.clientX,
      e.clientY,
      cardSurfaceEl.getBoundingClientRect(),
      FLEX_TILT_MAX_DEG
    );
    setTiltTarget(next.rotateX, next.rotateY);
  }

  function onCardPointerLeave() {
    pointerHoveringCard = false;
    setTiltTarget(0, 0);
  }

  function onDeviceOrientation(e: DeviceOrientationEvent) {
    if (destroyed || !tiltAllowed || pointerHoveringCard) return;
    if (
      e.beta === null ||
      e.gamma === null ||
      !Number.isFinite(e.beta) ||
      !Number.isFinite(e.gamma)
    ) {
      return;
    }
    const now = performance.now();
    const dt = gyroLastTime > 0 ? Math.max(0.001, (now - gyroLastTime) / 1000) : 1 / 60;
    gyroLastTime = now;
    const orientationAngle =
      typeof window !== "undefined" && typeof window.screen?.orientation?.angle === "number"
        ? window.screen.orientation.angle
        : 0;
    gyroState = stepGyroTilt(
      gyroState,
      { beta: e.beta, gamma: e.gamma, orientationAngle },
      dt,
      { maxDeg: FLEX_TILT_MAX_DEG }
    );
    setTiltTarget(gyroState.rotateX, gyroState.rotateY);
  }

  function attachGyroListener() {
    if (gyroListenerAttached || typeof window === "undefined") return;
    window.addEventListener("deviceorientation", onDeviceOrientation, { passive: true });
    gyroListenerAttached = true;
  }

  function maybeRequestGyroPermissionOnTouch(e: PointerEvent) {
    if (e.pointerType !== "touch" || gyroListenerAttached || gyroPermissionPrompted) return;
    if (typeof window === "undefined" || typeof DeviceOrientationEvent === "undefined") return;
    const ctor = DeviceOrientationEvent as unknown as {
      requestPermission?: () => Promise<string>;
    };
    if (typeof ctor.requestPermission !== "function") return;
    gyroPermissionPrompted = true;
    void ctor
      .requestPermission()
      .then((res) => {
        if (!destroyed && res === "granted") {
          attachGyroListener();
        }
      })
      .catch(() => {
        // Sensor permission denied or unavailable; pointer parallax fallback remains active.
      });
  }

  function measureModalTarget() {
    if (!modalSheetEl) return;
    const prevTransform = modalSheetEl.style.transform;
    const prevRadius = modalSheetEl.style.borderRadius;
    modalSheetEl.style.transform = "";
    modalSheetEl.style.borderRadius = "";
    const rect = modalSheetEl.getBoundingClientRect();
    const computedRadius = Number.parseFloat(getComputedStyle(modalSheetEl).borderTopLeftRadius);
    if (rect.width > 0 && rect.height > 0) {
      measuredTargetRect = {
        left: rect.left,
        top: rect.top,
        width: rect.width,
        height: rect.height,
      };
    }
    if (Number.isFinite(computedRadius) && computedRadius >= 0) {
      measuredTargetRadius = computedRadius;
    }
    modalSheetEl.style.transform = prevTransform;
    modalSheetEl.style.borderRadius = prevRadius;
  }

  function applyMorphFrame(progress: number, resting: boolean) {
    onMorphProgress?.(progress);
    if (!modalSheetEl) return;

    const frame = computeFlipMorphTransform(
      anchorRect,
      measuredTargetRect,
      progress,
      anchorRadius,
      measuredTargetRadius
    );

    if (resting && frame.isIdentity) {
      modalSheetEl.style.transform = "";
      modalSheetEl.style.borderRadius = "";
      modalSheetEl.style.opacity = "1";
      modalSheetEl.style.willChange = "";
      if (controlsPaneEl) {
        controlsPaneEl.style.opacity = "";
        controlsPaneEl.style.willChange = "";
      }
      if (modalBackdropEl) {
        modalBackdropEl.style.willChange = "";
        modalBackdropEl.style.opacity = onMorphProgress
          ? "0"
          : FLEX_UNDERLYING_MAX_SCRIM_OPACITY.toFixed(4);
      }
      return;
    }

    if (resting && morphTarget === 0) {
      modalSheetEl.style.transform = frame.transformCss;
      modalSheetEl.style.borderRadius = frame.borderRadiusCss;
      modalSheetEl.style.opacity = "0";
      modalSheetEl.style.willChange = "";
      if (controlsPaneEl) {
        controlsPaneEl.style.opacity = "0";
        controlsPaneEl.style.willChange = "";
      }
      if (modalBackdropEl) {
        modalBackdropEl.style.opacity = "0";
        modalBackdropEl.style.willChange = "";
      }
      return;
    }

    modalSheetEl.style.willChange = "transform, opacity";
    modalSheetEl.style.transform = frame.transformCss;
    modalSheetEl.style.borderRadius = frame.borderRadiusCss;
    modalSheetEl.style.opacity = frame.shellOpacity.toFixed(4);
    if (controlsPaneEl) {
      controlsPaneEl.style.willChange = "opacity";
      controlsPaneEl.style.opacity = frame.chromeOpacity.toFixed(4);
    }
    if (modalBackdropEl) {
      if (onMorphProgress) {
        modalBackdropEl.style.opacity = "0";
        modalBackdropEl.style.willChange = "";
      } else {
        modalBackdropEl.style.willChange = "opacity";
        modalBackdropEl.style.opacity = (
          FLEX_UNDERLYING_MAX_SCRIM_OPACITY * clampNumber(progress, 0, 1)
        ).toFixed(4);
      }
    }
  }

  function finishCloseIfNeeded() {
    if (closedNotified) return;
    closedNotified = true;
    abortCoverFetch();
    terminateActiveWorker("Flex Card modal closed");
    if (onClosed) {
      onClosed();
    } else {
      onClose();
    }
  }

  function tickMorph(now: number) {
    morphRafId = null;
    if (destroyed) return;
    const dt = morphLastTime > 0 ? Math.max(0, (now - morphLastTime) / 1000) : 1 / 60;
    morphLastTime = now;

    const next = stepSpring(
      morphSpring,
      morphTarget,
      dt,
      FLEX_MORPH_SPRING.stiffness,
      FLEX_MORPH_SPRING.damping,
      FLEX_MORPH_SPRING.precision,
      FLEX_MORPH_SPRING.velocityPrecision
    );
    morphSpring = { value: next.value, velocity: next.velocity };
    applyMorphFrame(next.value, next.settled);

    if (!next.settled) {
      morphRafId = requestAnimationFrame(tickMorph);
    } else {
      morphLastTime = 0;
      if (morphTarget === 0) {
        finishCloseIfNeeded();
      }
    }
  }

  function driveMorphTarget(nextTarget: number) {
    morphTarget = nextTarget;
    if (nextTarget === 1) {
      closedNotified = false;
    }
    if (reducedMotion) {
      cancelMorphRaf();
      morphSpring = { value: nextTarget, velocity: 0 };
      morphLastTime = 0;
      applyMorphFrame(nextTarget, true);
      if (nextTarget === 0) {
        finishCloseIfNeeded();
      }
      return;
    }
    if (morphRafId === null) {
      morphLastTime = performance.now();
      morphRafId = requestAnimationFrame(tickMorph);
    }
  }

  // Synchronize open/close spring target with true mid-flight interruption continuity
  $effect(() => {
    const target = effectiveOpen ? 1 : 0;
    if (!morphMounted) return;
    if (target === 0) {
      // Smoothly flatten tilt and immediately dispose any lingering worker heap on close
      pointerHoveringCard = false;
      setTiltTarget(0, 0, reducedMotion);
      terminateActiveWorker("Flex Card modal closed");
    }
    driveMorphTarget(target);
  });

  // Pause & flatten 3D tilt during cover drag, export, close, or reduced-motion
  $effect(() => {
    if (!tiltAllowed) {
      pointerHoveringCard = false;
      setTiltTarget(0, 0, reducedMotion);
    }
  });

  function cancelResizeMeasureRaf() {
    if (resizeMeasureRaf !== null) {
      cancelAnimationFrame(resizeMeasureRaf);
      resizeMeasureRaf = null;
    }
  }

  function disposeResources() {
    destroyed = true;
    abortCoverFetch();
    cancelResizeMeasureRaf();
    cancelMorphRaf();
    cancelTiltRaf();
    clearTiltLayerWillChange();
    if (modalSheetEl) modalSheetEl.style.willChange = "";
    if (modalBackdropEl) modalBackdropEl.style.willChange = "";
    if (controlsPaneEl) controlsPaneEl.style.willChange = "";
    onMorphProgress?.(0);
    terminateActiveWorker("Flex Card modal unmounted");
    if (originalCoverBlobUrl) {
      URL.revokeObjectURL(originalCoverBlobUrl);
      originalCoverBlobUrl = null;
    }
    if (customCoverBlobUrl) {
      URL.revokeObjectURL(customCoverBlobUrl);
      customCoverBlobUrl = null;
    }
    originalCoverBlob = null;
    customCoverFile = null;
    if (wheelCanvasEl) {
      wheelCanvasEl.width = 0;
      wheelCanvasEl.height = 0;
    }
  }

  function handleRequestClose() {
    if (exportingAction !== null || !effectiveOpen) return;
    if (onClosed) {
      onClose();
    } else {
      internalClosing = true;
    }
  }

  onMount(() => {
    selectedTags = cleanTags.slice(0, 4);
    if (coverToken && coverToken !== loadedCoverToken) {
      void loadOriginalCover(coverToken);
    }

    reducedMotion = prefersReducedMotion();
    measureModalTarget();
    morphMounted = true;

    const initialTarget = effectiveOpen ? 1 : 0;
    if (reducedMotion) {
      morphSpring = { value: initialTarget, velocity: 0 };
      applyMorphFrame(initialTarget, true);
    } else {
      morphSpring = { value: 0, velocity: 0 };
      applyMorphFrame(0, false);
      driveMorphTarget(initialTarget);
    }

    // Attach mobile gyroscope directly when no explicit permission gate is required
    if (typeof window !== "undefined" && typeof DeviceOrientationEvent !== "undefined") {
      const ctor = DeviceOrientationEvent as unknown as {
        requestPermission?: () => Promise<string>;
      };
      if (typeof ctor.requestPermission !== "function") {
        attachGyroListener();
      }
    }

    const onResize = () => {
      if (typeof window !== "undefined") {
        viewportWidth = window.innerWidth;
      }
      if (destroyed || morphRafId !== null || morphTarget !== 1) return;
      if (resizeMeasureRaf !== null) return;
      resizeMeasureRaf = requestAnimationFrame(() => {
        resizeMeasureRaf = null;
        if (destroyed || morphRafId !== null || morphTarget !== 1) return;
        measureModalTarget();
      });
    };
    const onVisibilityChange = () => {
      pageVisible = !document.hidden;
    };
    const reducedMql =
      typeof window !== "undefined" && typeof window.matchMedia === "function"
        ? window.matchMedia("(prefers-reduced-motion: reduce)")
        : null;
    const onReducedMotionChange = (ev: MediaQueryListEvent) => {
      reducedMotion = ev.matches;
      if (ev.matches) {
        setTiltTarget(0, 0, true);
        driveMorphTarget(effectiveOpen ? 1 : 0);
      }
    };

    const unregisterBack = router.registerBackInterceptor(() => {
      if (effectiveOpen && exportingAction === null) {
        handleRequestClose();
        return true;
      }
      return false;
    });
    const onKeydown = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || !effectiveOpen) return;
      if (exportingAction !== null) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      handleRequestClose();
    };

    window.addEventListener("resize", onResize, { passive: true });
    window.addEventListener("keydown", onKeydown, { capture: true });
    document.addEventListener("visibilitychange", onVisibilityChange);
    reducedMql?.addEventListener("change", onReducedMotionChange);

    return () => {
      unregisterBack();
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKeydown, { capture: true });
      document.removeEventListener("visibilitychange", onVisibilityChange);
      reducedMql?.removeEventListener("change", onReducedMotionChange);
      if (gyroListenerAttached) {
        window.removeEventListener("deviceorientation", onDeviceOrientation);
        gyroListenerAttached = false;
      }
    };
  });

  onDestroy(() => {
    disposeResources();
  });
</script>

<div
  class="fixed inset-0 z-50 flex items-end justify-center p-0 sm:items-center sm:p-4"
  style="padding-top: max(0.75rem, var(--safe-top)); padding-left: var(--safe-left); padding-right: var(--safe-right); pointer-events: {effectiveOpen ? 'auto' : 'none'};"
  role="dialog"
  aria-modal="true"
  aria-label={ft.flexCardModalTitle}
  data-flex-modal-root
  data-anchor-x={anchorRect ? Math.round(anchorRect.left) : undefined}
  data-anchor-y={anchorRect ? Math.round(anchorRect.top) : undefined}
  data-anchor-w={anchorRect ? Math.round(anchorRect.width) : undefined}
  data-anchor-h={anchorRect ? Math.round(anchorRect.height) : undefined}
>
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={modalBackdropEl}
    onclick={handleRequestClose}
    class="fixed inset-0"
    style="background-color: {onMorphProgress ? 'transparent' : '#000'}; opacity: 0;"
  ></div>

  <div
    bind:this={modalSheetEl}
    data-flex-modal-sheet
    class="modal-cq relative z-10 flex max-h-[calc(100dvh-1rem-var(--safe-top))] w-full max-w-5xl flex-col overflow-hidden rounded-t-3xl border-t shadow-2xl sm:max-h-[min(90dvh,860px)] sm:rounded-2xl sm:border"
    style="background-color: var(--surface); border-color: var(--border); box-shadow: var(--shadow-lg); transform-origin: center center; opacity: 0;"
  >
    <!-- Header -->
    <div
      class="flex shrink-0 items-center justify-between gap-3 border-b px-4 py-3 sm:px-5"
      style="border-color: var(--border);"
    >
      <div class="flex min-w-0 items-center gap-2">
        <span
          class="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-xl"
          style="background-color: var(--accent-soft); color: var(--accent);"
        >
          <Sparkles size={16} />
        </span>
        <div class="min-w-0">
          <h2 class="truncate text-sm font-bold tracking-tight sm:text-base">
            {ft.flexCardModalTitle}
          </h2>
        </div>
      </div>

      <button
        type="button"
        use:pressable
        disabled={exportingAction !== null}
        onclick={handleRequestClose}
        aria-label={ft.flexCardClose}
        class="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border disabled:opacity-45"
        style="background-color: var(--surface-subtle); border-color: var(--border); color: var(--text-muted);"
      >
        <X size={16} />
      </button>
    </div>

    <!-- Main Composer Body (Preview + Controls) -->
    <div class="grid min-h-0 flex-1 grid-cols-1 overflow-y-auto overscroll-contain lg:grid-cols-[minmax(320px,420px)_1fr] lg:overflow-hidden">
      <!-- Live Flex Card Preview Pane -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        onpointerdown={maybeRequestGyroPermissionOnTouch}
        class="flex flex-col items-center justify-center gap-3 border-b px-4 py-5 lg:overflow-y-auto lg:border-r lg:border-b-0 lg:px-6"
        style="background-color: var(--surface-subtle); border-color: var(--border);"
      >
        <!-- Phase 4 motion surface (`data-flex-card-surface`): GPU 3D tilt, specular glare, RGB chromatic aberration & live Radiant orbs -->
        <div
          bind:this={cardSurfaceEl}
          onpointerenter={onCardPointerEnter}
          onpointermove={onCardPointerMove}
          onpointerleave={onCardPointerLeave}
          data-flex-card-surface
          data-flex-bg-mode={bgMode}
          data-flex-aspect={aspectRatio}
          data-flex-export-mode={effectiveExportFormat}
          data-radiant-motion={radiantMotionActive ? "running" : "paused"}
          class="relative flex shrink-0 flex-col items-center overflow-hidden select-none"
          style="
            width: {previewBaseWidth}px;
            height: {previewBaseHeight}px;
            border-radius: {previewLayout.cardRadius}px;
            padding: {previewLayout.padY}px {previewLayout.padX}px;
            background: {cardBackgroundCss()};
            border: 1.5px solid {contrast.cardBorder};
            color: {contrast.textPrimary};
            box-shadow: 0 18px 40px rgba(0, 0, 0, 0.28);
            transform-origin: center center;
          "
        >
          <!-- Live Continuous GPU-Composited Radiant Gradient Orbs (transform-only; paused in Solid/close/export/reduced-motion) -->
          {#if bgMode === "radiant"}
            <div
              aria-hidden="true"
              data-flex-radiant-layer
              class="pointer-events-none absolute inset-0 z-0 overflow-hidden"
            >
              <div
                class="flex-radiant-orb flex-radiant-orb-a"
                style="
                  background: radial-gradient(circle at center, {radiantStops.orbA}94 0%, {radiantStops.orbA}36 46%, transparent 72%);
                  animation-play-state: {radiantMotionActive ? 'running' : 'paused'};
                  will-change: {radiantMotionActive ? 'transform' : 'auto'};
                "
              ></div>
              <div
                class="flex-radiant-orb flex-radiant-orb-b"
                style="
                  background: radial-gradient(circle at center, {radiantStops.orbB}88 0%, {radiantStops.orbB}2e 48%, transparent 72%);
                  animation-play-state: {radiantMotionActive ? 'running' : 'paused'};
                  will-change: {radiantMotionActive ? 'transform' : 'auto'};
                "
              ></div>
              <div
                class="flex-radiant-orb flex-radiant-wash"
                style="
                  background: radial-gradient(ellipse 68% 54% at 50% 42%, {radiantStops.secondary}54 0%, {radiantStops.orbA}24 44%, transparent 74%);
                  animation-play-state: {radiantMotionActive ? 'running' : 'paused'};
                  will-change: {radiantMotionActive ? 'transform' : 'auto'};
                "
              ></div>
            </div>
          {/if}

          <!-- Subtle top specular glaze -->
          <div
            class="pointer-events-none absolute inset-x-0 top-0 z-[1] h-1/3"
            aria-hidden="true"
            style="background: linear-gradient(180deg, {contrast.isLightBackground
              ? 'rgba(255,255,255,0.28)'
              : 'rgba(255,255,255,0.12)'} 0%, transparent 100%);"
          ></div>

          <!-- Draggable Cover Container (strictly locked dimensions regardless of textScale) -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            bind:this={coverBoxEl}
            onpointerdown={onCoverPointerDown}
            onpointermove={onCoverPointerMove}
            onpointerup={onCoverPointerUp}
            onpointercancel={onCoverPointerUp}
            class="relative z-10 shrink-0 overflow-hidden {activeCoverUrl
              ? draggingCover
                ? 'cursor-grabbing'
                : 'cursor-grab'
              : ''}"
            style="
              width: {previewLayout.coverRect.width}px;
              height: {previewLayout.coverRect.height}px;
              margin-top: {Math.max(0, previewLayout.coverRect.y - previewLayout.padY)}px;
              border-radius: {previewLayout.coverRect.radius}px;
              border: 1px solid {contrast.cardBorder};
              background-color: {contrast.panelBg};
              box-shadow: {coverShadowCss};
              touch-action: none;
            "
          >
            {#if activeCoverUrl}
              <img
                bind:this={previewCoverImgEl}
                src={activeCoverUrl}
                alt={title}
                crossorigin="anonymous"
                draggable="false"
                onload={() => {
                  coverError = false;
                  if (!useCustomCover && !originalCoverBlob && previewCoverImgEl) {
                    void captureImgElementBlob(previewCoverImgEl).then((captured) => {
                      if (captured && !originalCoverBlob && !destroyed) {
                        originalCoverBlob = captured;
                        void extractPaletteFromBlob(captured, true);
                      }
                    });
                  }
                }}
                onerror={() => {
                  if (!useCustomCover && !originalCoverBlobUrl) {
                    coverError = true;
                  }
                }}
                class="h-full w-full object-cover will-change-transform"
                style="transform: {coverImgTransformCss()};"
              />
            {:else if coverLoading}
              <div class="flex h-full w-full items-center justify-center">
                <LatticeLoader size="sm" tone="inherit" inline />
              </div>
            {:else if coverError && coverToken}
              <div class="flex h-full w-full flex-col items-center justify-center gap-2 p-2 text-center">
                <ImageIcon size={24} class="opacity-50" />
                <button
                  type="button"
                  onclick={(e) => {
                    e.stopPropagation();
                    if (coverToken) void loadOriginalCover(coverToken);
                  }}
                  class="inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[10px] font-semibold"
                  style="border-color: {contrast.pillBorder}; background-color: {contrast.pillBg}; color: {contrast.textPrimary};"
                >
                  <RefreshCw size={10} />
                  <span>{ft.flexCardRetryCover}</span>
                </button>
              </div>
            {:else}
              <div class="flex h-full w-full items-center justify-center opacity-50">
                <ImageIcon size={28} />
              </div>
            {/if}
          </div>

          <!-- Manga Title (line-clamped to 2 lines, scaled by textScale) with GPU-composited angle-reactive RGB fringe -->
          <div
            class="relative z-10 flex w-full flex-col items-center text-center"
            style="margin-top: {Math.round(previewBaseHeight * (isGifPreview ? 0.042 : 0.026))}px;"
          >
            <div class="relative max-w-full">
              <span
                bind:this={titleRedEl}
                aria-hidden="true"
                data-flex-ca-title-red
                class="pointer-events-none absolute inset-0 line-clamp-2 max-w-full font-extrabold tracking-tight select-none"
                style="
                  font-size: {previewLayout.titleFontSize.toFixed(2)}px;
                  line-height: 1.18;
                  color: #ff3b6b;
                  opacity: 0;
                "
              >
                {title}
              </span>
              <span
                bind:this={titleCyanEl}
                aria-hidden="true"
                data-flex-ca-title-cyan
                class="pointer-events-none absolute inset-0 line-clamp-2 max-w-full font-extrabold tracking-tight select-none"
                style="
                  font-size: {previewLayout.titleFontSize.toFixed(2)}px;
                  line-height: 1.18;
                  color: #22d3ee;
                  opacity: 0;
                "
              >
                {title}
              </span>
              <h3
                class="relative z-10 line-clamp-2 max-w-full font-extrabold tracking-tight"
                style="
                  font-size: {previewLayout.titleFontSize.toFixed(2)}px;
                  line-height: 1.18;
                  color: {contrast.textPrimary};
                  text-shadow: {textShadowCss};
                "
              >
                {title}
              </h3>
            </div>

            <!-- ANTI-CROP RT-MAGA BRANDING LOCKUP:
                 Always visible (non-toggleable), strictly ~1/3 of BASE title size (immune to textScale),
                 anchored DIRECTLY BENEATH the manga title (never at a croppable outer corner). -->
            <div
              data-flex-brand-lockup
              data-logo-variant={contrast.logoVariant}
              class="inline-flex items-center justify-center"
              style="
                margin-top: {previewLayout.brandGapFromTitle}px;
                gap: {(previewLayout.brandIconSize * 0.34).toFixed(2)}px;
                height: {previewLayout.brandLockupHeight.toFixed(2)}px;
              "
            >
              <svg
                width={previewLayout.brandIconSize}
                height={previewLayout.brandIconSize}
                viewBox="0 0 100 100"
                fill="none"
                aria-hidden="true"
                class="shrink-0"
              >
                <rect x="3" y="3" width="94" height="94" rx="24" fill={contrast.logoSquircleBg} />
                <path
                  d="M21 31.8C21 28.4 24.7 26.4 27.6 28.2L50 41.8L72.4 28.2C75.3 26.4 79 28.4 79 31.8V61.2C79 61.9 78.5 62.5 77.8 62.7C69.1 64.9 60.4 68.7 52.8 73.7V53.6L50 51.9L47.2 53.6V73.7C39.6 68.7 30.9 64.9 22.2 62.7C21.5 62.5 21 61.9 21 61.2V31.8Z"
                  fill={contrast.logoPaperFill}
                />
                <path
                  d="M49.5 52.7L75.6 37.6V41.5L53.4 54.4V73.7H49.5V52.7Z"
                  fill={contrast.logoInkFill}
                />
                <path
                  d="M53.4 54.4L75.6 41.5V60.2C68.1 62.5 60.6 66.2 53.4 70.9V54.4Z"
                  fill={contrast.logoAccentFill}
                />
              </svg>
              <span
                class="font-bold tracking-tight"
                style="
                  font-size: {previewLayout.brandFontSize.toFixed(2)}px;
                  line-height: 1;
                  color: {contrast.textSecondary};
                "
              >
                Rt-Maga
              </span>
            </div>
          </div>

          <!-- Static-only Metadata, Tags & Personal Note (STRICTLY stripped in Radiant GIF mode) -->
          {#if !isGifPreview}
            <div
              class="relative z-10 flex w-full flex-col items-center overflow-hidden"
              style="margin-top: {previewLayout.sectionGap}px; gap: {Math.max(4, Math.round(previewLayout.sectionGap * 0.72))}px;"
            >
              {#if showChapterStats || (showStatus && cleanStatus) || (showScanlationGroup && cleanGroup) || (ageRatingAvailable && showAgeRating)}
                <div class="flex flex-wrap items-center justify-center gap-1">
                  {#if showChapterStats}
                    <span
                      class="inline-flex items-center rounded-full border font-semibold"
                      style="
                        font-size: {previewLayout.metaFontSize.toFixed(2)}px;
                        padding: 2px 7px;
                        background-color: {contrast.pillBg};
                        border-color: {contrast.pillBorder};
                        color: {contrast.textPrimary};
                        box-shadow: {elementShadowCss};
                      "
                    >
                      {totalChapters > 0
                        ? `${chaptersRead}/${totalChapters} ${ft.flexCardChaptersUnit}`
                        : `${chaptersRead} ${ft.flexCardChaptersUnit}`}
                    </span>
                    {#if completedReading}
                      <span
                        class="inline-flex items-center gap-0.5 rounded-full border font-bold"
                        style="
                          font-size: {previewLayout.metaFontSize.toFixed(2)}px;
                          padding: 2px 7px;
                          background-color: {contrast.completedBg};
                          border-color: {contrast.completedText};
                          color: {contrast.completedText};
                          box-shadow: {elementShadowCss};
                        "
                      >
                        <CheckCircle2 size={Math.max(8, Math.round(previewLayout.metaFontSize))} />
                        <span>{ft.flexCardCompletedShort}</span>
                      </span>
                    {/if}
                  {/if}

                  {#if showStatus && cleanStatus}
                    <span
                      class="inline-flex items-center rounded-full border font-semibold capitalize"
                      style="
                        font-size: {previewLayout.metaFontSize.toFixed(2)}px;
                        padding: 2px 7px;
                        background-color: {contrast.pillBg};
                        border-color: {contrast.pillBorder};
                        color: {contrast.textSecondary};
                        box-shadow: {elementShadowCss};
                      "
                    >
                      {cleanStatus}
                    </span>
                  {/if}

                  {#if showScanlationGroup && cleanGroup}
                    <span
                      class="max-w-[140px] truncate rounded-full border font-semibold"
                      style="
                        font-size: {previewLayout.metaFontSize.toFixed(2)}px;
                        padding: 2px 7px;
                        background-color: {contrast.pillBg};
                        border-color: {contrast.pillBorder};
                        color: {contrast.textSecondary};
                        box-shadow: {elementShadowCss};
                      "
                    >
                      {cleanGroup}
                    </span>
                  {/if}

                  {#if ageRatingAvailable && showAgeRating}
                    <span
                      class="inline-flex items-center rounded-full border font-bold uppercase"
                      style="
                        font-size: {previewLayout.metaFontSize.toFixed(2)}px;
                        padding: 2px 7px;
                        background-color: {contrast.pillBg};
                        border-color: {contrast.pillBorder};
                        color: {contrast.textPrimary};
                        box-shadow: {elementShadowCss};
                      "
                    >
                      {settingsStore.t.mangaAgeRatingLabel}: {ageRating?.trim()}
                    </span>
                  {/if}
                </div>
              {/if}

              {#if selectedTags.length > 0}
                <div class="flex max-h-[38px] flex-wrap items-center justify-center gap-1 overflow-hidden">
                  {#each selectedTags as tag (tag)}
                    <span
                      class="max-w-[110px] truncate rounded-full border font-medium"
                      style="
                        font-size: {previewLayout.tagFontSize.toFixed(2)}px;
                        padding: 1.5px 6px;
                        background-color: {contrast.pillBg};
                        border-color: {contrast.pillBorder};
                        color: {contrast.textSecondary};
                        box-shadow: {elementShadowCss};
                      "
                    >
                      {tag}
                    </span>
                  {/each}
                </div>
              {/if}

              {#if personalNote.trim().length > 0}
                <div
                  class="w-full rounded-xl border px-2.5 py-1.5 text-center"
                  style="
                    background-color: {contrast.panelBg};
                    border-color: {contrast.panelBorder};
                    box-shadow: {elementShadowCss};
                  "
                >
                  <p
                    class="line-clamp-4 break-words font-medium"
                    style="
                      font-size: {previewLayout.noteFontSize.toFixed(2)}px;
                      line-height: 1.32;
                      color: {contrast.textPrimary};
                    "
                  >
                    {notePreview.displayedText}
                  </p>
                </div>
              {/if}
            </div>
          {/if}

          <!-- GPU-composited Specular Glare Sweep Overlay (transform + opacity only) -->
          <div
            bind:this={glareOverlayEl}
            aria-hidden="true"
            data-flex-specular-glare
            class="pointer-events-none absolute z-20"
            style="
              width: 180%;
              height: 180%;
              left: -40%;
              top: -40%;
              background: radial-gradient(circle at center, {contrast.isLightBackground
                ? 'rgba(255, 255, 255, 0.62) 0%, rgba(255, 255, 255, 0.2) 28%'
                : 'rgba(255, 255, 255, 0.48) 0%, rgba(255, 255, 255, 0.14) 28%'}, transparent 60%);
              opacity: 0;
              transform: translate3d(0%, 0%, 0);
            "
          ></div>

          <!-- GPU-composited Angle-Reactive RGB Chromatic Aberration Edge Fringes (transform + opacity only) -->
          <div
            bind:this={edgeRedEl}
            aria-hidden="true"
            data-flex-ca-edge-red
            class="pointer-events-none absolute inset-0 z-20"
            style="
              border-radius: inherit;
              border: 1.5px solid rgba(255, 59, 107, 0.72);
              box-shadow: inset 0 0 12px rgba(255, 59, 107, 0.22);
              opacity: 0;
              transform: translate3d(0px, 0px, 0);
            "
          ></div>
          <div
            bind:this={edgeCyanEl}
            aria-hidden="true"
            data-flex-ca-edge-cyan
            class="pointer-events-none absolute inset-0 z-20"
            style="
              border-radius: inherit;
              border: 1.5px solid rgba(34, 211, 238, 0.72);
              box-shadow: inset 0 0 12px rgba(34, 211, 238, 0.22);
              opacity: 0;
              transform: translate3d(0px, 0px, 0);
            "
          ></div>
        </div>

        {#if isGifPreview}
          <span
            class="rounded-full px-2.5 py-0.5 text-[11px] font-semibold"
            style="background-color: var(--accent-soft); color: var(--accent);"
          >
            {ft.flexCardExportGifLabel}
          </span>
        {/if}
      </div>

      <!-- Scrollable Controls Pane -->
      <div
        bind:this={controlsPaneEl}
        class="flex flex-col gap-4 p-4 sm:p-5 lg:overflow-y-auto lg:overscroll-contain"
      >
        <!-- Row 1: Aspect Ratio & Background Mode -->
        <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div class="flex flex-col gap-1.5">
            <span class="text-[11px] font-semibold uppercase tracking-wide" style="color: var(--text-muted);">
              {ft.flexCardAspectRatioLabel}
            </span>
            <div class="grid grid-cols-2 gap-1.5 rounded-xl border p-1" style="background-color: var(--surface-subtle); border-color: var(--border);">
              <button
                type="button"
                use:pressable
                onclick={() => {
                  aspectRatio = "4:5";
                }}
                class="min-h-[34px] rounded-lg px-2.5 text-xs font-semibold transition-colors"
                style="background-color: {aspectRatio === '4:5' ? 'var(--accent)' : 'transparent'}; color: {aspectRatio === '4:5' ? 'var(--accent-fg, #fff)' : 'var(--text)'};"
              >
                {ft.flexCardAspectPost}
              </button>
              <button
                type="button"
                use:pressable
                onclick={() => {
                  aspectRatio = "9:16";
                }}
                class="min-h-[34px] rounded-lg px-2.5 text-xs font-semibold transition-colors"
                style="background-color: {aspectRatio === '9:16' ? 'var(--accent)' : 'transparent'}; color: {aspectRatio === '9:16' ? 'var(--accent-fg, #fff)' : 'var(--text)'};"
              >
                {ft.flexCardAspectStory}
              </button>
            </div>
          </div>

          <div class="flex flex-col gap-1.5">
            <span class="text-[11px] font-semibold uppercase tracking-wide" style="color: var(--text-muted);">
              {ft.flexCardBgModeLabel}
            </span>
            <div class="grid grid-cols-2 gap-1.5 rounded-xl border p-1" style="background-color: var(--surface-subtle); border-color: var(--border);">
              <button
                type="button"
                use:pressable
                onclick={() => {
                  bgMode = "solid";
                }}
                class="min-h-[34px] rounded-lg px-2.5 text-xs font-semibold transition-colors"
                style="background-color: {bgMode === 'solid' ? 'var(--accent)' : 'transparent'}; color: {bgMode === 'solid' ? 'var(--accent-fg, #fff)' : 'var(--text)'};"
              >
                {ft.flexCardBgSolid}
              </button>
              <button
                type="button"
                use:pressable
                onclick={() => {
                  bgMode = "radiant";
                }}
                class="min-h-[34px] rounded-lg px-2.5 text-xs font-semibold transition-colors"
                style="background-color: {bgMode === 'radiant' ? 'var(--accent)' : 'transparent'}; color: {bgMode === 'radiant' ? 'var(--accent-fg, #fff)' : 'var(--text)'};"
              >
                {ft.flexCardBgRadiant}
              </button>
            </div>
          </div>
        </div>

        <!-- Color Wheel & Auto-Extracted Cover Swatches -->
        <section
          class="flex flex-col gap-3 rounded-2xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-1.5 text-xs font-bold">
              <Palette size={14} style="color: var(--accent);" />
              <span>{ft.flexCardColorWheelLabel}</span>
            </div>
            <div class="flex items-center gap-1.5">
              <span
                class="h-4 w-4 rounded-full border"
                style="background-color: {bgColor}; border-color: var(--border-strong);"
              ></span>
              <span class="font-mono text-[11px] uppercase" style="color: var(--text-muted);">
                {bgColor}
              </span>
            </div>
          </div>

          <div class="flex flex-col items-center gap-4 sm:flex-row sm:items-center">
            <!-- Interactive Circular HSV Color Wheel -->
            <div class="relative shrink-0" style="width: 148px; height: 148px;">
              <canvas
                bind:this={wheelCanvasEl}
                onpointerdown={(e) => {
                  draggingWheel = true;
                  (e.currentTarget as HTMLCanvasElement).setPointerCapture(e.pointerId);
                  updateColorFromWheelPointer(e);
                }}
                onpointermove={(e) => {
                  if (draggingWheel) updateColorFromWheelPointer(e);
                }}
                onpointerup={(e) => {
                  draggingWheel = false;
                  try {
                    (e.currentTarget as HTMLCanvasElement).releasePointerCapture(e.pointerId);
                  } catch {
                    // Ignore.
                  }
                }}
                class="h-full w-full cursor-crosshair rounded-full"
                style="touch-action: none;"
              ></canvas>
              <!-- Live reticle indicator -->
              <span
                class="pointer-events-none absolute h-4 w-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow"
                style="
                  left: {(74 + Math.cos((wheelHue * Math.PI) / 180) * wheelSat * 71).toFixed(1)}px;
                  top: {(74 + Math.sin((wheelHue * Math.PI) / 180) * wheelSat * 71).toFixed(1)}px;
                  background-color: {bgColor};
                  box-shadow: 0 0 0 1.5px rgba(0,0,0,0.45);
                "
              ></span>
            </div>

            <div class="flex w-full min-w-0 flex-1 flex-col gap-3">
              <!-- Brightness / Lightness control -->
              <label class="flex flex-col gap-1">
                <div class="flex items-center justify-between text-[11px] font-medium" style="color: var(--text-muted);">
                  <span>{ft.flexCardLightnessLabel}</span>
                  <span>{Math.round(wheelVal * 100)}%</span>
                </div>
                <input
                  type="range"
                  min="0.08"
                  max="1"
                  step="0.01"
                  value={wheelVal}
                  oninput={(e) => {
                    const nextV = Number((e.currentTarget as HTMLInputElement).value);
                    applyHsv(wheelHue, wheelSat, nextV);
                  }}
                  class="w-full accent-[var(--accent)]"
                />
              </label>

              <!-- 1-Tap Cover-Extracted Palette Swatches -->
              <div class="flex flex-col gap-1.5">
                <span class="text-[11px] font-medium" style="color: var(--text-muted);">
                  {ft.flexCardPaletteSwatchesLabel}
                </span>
                <div class="flex flex-wrap items-center gap-2">
                  {#each coverSwatches as swatch (swatch)}
                    {@const isActive = bgColor.toLowerCase() === swatch.toLowerCase()}
                    <button
                      type="button"
                      use:pressable
                      onclick={() => syncWheelFromHex(swatch)}
                      title={swatch}
                      aria-label={swatch}
                      class="relative flex h-8 w-8 items-center justify-center rounded-full border-2 transition-transform"
                      style="
                        background-color: {swatch};
                        border-color: {isActive ? 'var(--accent)' : 'var(--border-strong)'};
                      "
                    >
                      {#if isActive}
                        <Check
                          size={13}
                          style="color: {computeFlexContrastTheme('solid', swatch).textPrimary};"
                        />
                      {/if}
                    </button>
                  {/each}
                </div>
              </div>
            </div>
          </div>
        </section>

        <!-- Cover Replacement & Framing -->
        <section
          class="flex flex-col gap-3 rounded-2xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-1.5 text-xs font-bold">
              <ImageIcon size={14} style="color: var(--accent);" />
              <span>{ft.flexCardCoverSectionLabel}</span>
            </div>
            <div class="flex items-center gap-1.5">
              <input
                bind:this={fileInputEl}
                type="file"
                accept="image/*"
                class="hidden"
                onchange={handleCustomCoverPicked}
              />
              <button
                type="button"
                use:pressable
                onclick={() => fileInputEl?.click()}
                class="btn-3d btn-3d-surface inline-flex min-h-[30px] items-center gap-1.5 rounded-lg px-2.5 text-[11px] font-semibold"
              >
                <Upload size={12} />
                <span>{ft.flexCardUploadCover}</span>
              </button>
              <button
                type="button"
                use:pressable
                onclick={resetCoverFraming}
                class="btn-3d btn-3d-subtle inline-flex min-h-[30px] items-center gap-1 rounded-lg px-2 text-[11px] font-medium"
                title={ft.flexCardResetCover}
              >
                <RotateCcw size={12} />
                <span>{ft.flexCardResetCover}</span>
              </button>
            </div>
          </div>

          {#if customCoverFile}
            <div class="flex items-center justify-between gap-3">
              <span class="text-xs font-medium">{ft.flexCardUseCustomCover}</span>
              <ToggleSwitch
                checked={useCustomCover}
                ariaLabel={ft.flexCardUseCustomCover}
                size="sm"
                onchange={(next) => {
                  useCustomCover = next;
                }}
              />
            </div>
          {/if}

          <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <label class="flex flex-col gap-1">
              <div class="flex items-center justify-between text-[11px]" style="color: var(--text-muted);">
                <span>{ft.flexCardCoverZoom}</span>
                <span>{Math.round(coverZoom * 100)}%</span>
              </div>
              <input
                type="range"
                min="1"
                max="2.5"
                step="0.05"
                bind:value={coverZoom}
                class="w-full accent-[var(--accent)]"
              />
            </label>
            <label class="flex flex-col gap-1">
              <div class="flex items-center justify-between text-[11px]" style="color: var(--text-muted);">
                <span>{ft.flexCardCoverPanX}</span>
                <span>{Math.round(coverPanX * 100)}%</span>
              </div>
              <input
                type="range"
                min="-1"
                max="1"
                step="0.02"
                bind:value={coverPanX}
                class="w-full accent-[var(--accent)]"
              />
            </label>
            <label class="flex flex-col gap-1">
              <div class="flex items-center justify-between text-[11px]" style="color: var(--text-muted);">
                <span>{ft.flexCardCoverPanY}</span>
                <span>{Math.round(coverPanY * 100)}%</span>
              </div>
              <input
                type="range"
                min="-1"
                max="1"
                step="0.02"
                bind:value={coverPanY}
                class="w-full accent-[var(--accent)]"
              />
            </label>
          </div>
        </section>

        <!-- Typography-Only Scaling & Single Binary Drop Shadow Toggle -->
        <section
          class="flex flex-col gap-3 rounded-2xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <label class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between text-xs font-bold">
              <span class="inline-flex items-center gap-1.5">
                <Type size={14} style="color: var(--accent);" />
                <span>{ft.flexCardTextScaleLabel}</span>
              </span>
              <span class="font-mono text-xs" style="color: var(--accent);">
                {Math.round(textScale * 100)}%
              </span>
            </div>
            <input
              type="range"
              min={FLEX_TEXT_SCALE_MIN}
              max={FLEX_TEXT_SCALE_MAX}
              step={FLEX_TEXT_SCALE_STEP}
              value={textScale}
              oninput={(e) => {
                textScale = clampTextScale(Number((e.currentTarget as HTMLInputElement).value));
              }}
              class="w-full accent-[var(--accent)]"
            />
          </label>

          <!-- STRICT: Single binary On/Off toggle for Element Drop Shadows (ZERO shadow sliders!) -->
          <div class="flex items-center justify-between gap-3 border-t pt-2.5" style="border-color: var(--border);">
            <span class="text-xs font-semibold">{ft.flexCardDropShadowToggle}</span>
            <ToggleSwitch
              checked={dropShadowsEnabled}
              ariaLabel={ft.flexCardDropShadowToggle}
              size="sm"
              onchange={(next) => {
                dropShadowsEnabled = next;
              }}
            />
          </div>
        </section>

        <!-- Card Details, Tags & Personal Note (hidden/inactive when Radiant GIF stripped mode selected) -->
        {#if !isGifPreview}
          <section
            class="flex flex-col gap-3 rounded-2xl border p-3.5"
            style="background-color: var(--surface-subtle); border-color: var(--border);"
          >
            <div class="flex items-center gap-1.5 text-xs font-bold">
              <SlidersHorizontal size={14} style="color: var(--accent);" />
              <span>{ft.flexCardFieldsSectionLabel}</span>
            </div>

            <div class="flex flex-col divide-y" style="border-color: var(--border);">
              <div class="flex items-center justify-between gap-3 py-2 first:pt-0">
                <span class="text-xs font-medium">{ft.flexCardStatsToggle}</span>
                <ToggleSwitch
                  checked={showChapterStats}
                  ariaLabel={ft.flexCardStatsToggle}
                  size="sm"
                  onchange={(next) => {
                    showChapterStats = next;
                  }}
                />
              </div>

              {#if cleanStatus}
                <div class="flex items-center justify-between gap-3 py-2" style="border-color: var(--border);">
                  <span class="text-xs font-medium">{ft.flexCardStatusToggle}</span>
                  <ToggleSwitch
                    checked={showStatus}
                    ariaLabel={ft.flexCardStatusToggle}
                    size="sm"
                    onchange={(next) => {
                      showStatus = next;
                    }}
                  />
                </div>
              {/if}

              {#if cleanGroup}
                <div class="flex items-center justify-between gap-3 py-2" style="border-color: var(--border);">
                  <span class="text-xs font-medium">{ft.flexCardGroupToggle}</span>
                  <ToggleSwitch
                    checked={showScanlationGroup}
                    ariaLabel={ft.flexCardGroupToggle}
                    size="sm"
                    onchange={(next) => {
                      showScanlationGroup = next;
                    }}
                  />
                </div>
              {/if}

              <!-- STRICT AGE-RATING OMISSION: Toggle control is completely omitted when metadata has no ageRating -->
              {#if ageRatingAvailable}
                <div class="flex items-center justify-between gap-3 py-2" style="border-color: var(--border);">
                  <span class="text-xs font-medium">
                    {ft.flexCardAgeRatingToggle} ({ageRating?.trim()})
                  </span>
                  <ToggleSwitch
                    checked={showAgeRating}
                    ariaLabel={ft.flexCardAgeRatingToggle}
                    size="sm"
                    onchange={(next) => {
                      showAgeRating = next;
                    }}
                  />
                </div>
              {/if}
            </div>

            <!-- Selectable Compact Tags -->
            {#if cleanTags.length > 0}
              <div class="flex flex-col gap-1.5 border-t pt-2.5" style="border-color: var(--border);">
                <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
                  {ft.flexCardTagsLabel} ({selectedTags.length}/{Math.min(cleanTags.length, 8)})
                </span>
                <div class="flex flex-wrap gap-1.5">
                  {#each cleanTags.slice(0, 18) as tag (tag)}
                    {@const active = selectedTags.includes(tag)}
                    <button
                      type="button"
                      use:pressable
                      aria-pressed={active}
                      onclick={() => toggleTag(tag)}
                      class="pill-3d rounded-lg border px-2 py-0.5 text-[11px] font-medium"
                      style="
                        border-color: {active ? 'var(--accent)' : 'var(--border)'};
                        background-color: {active ? 'var(--accent-soft)' : 'var(--surface)'};
                        color: {active ? 'var(--accent)' : 'var(--text-muted)'};
                      "
                    >
                      {tag}
                    </button>
                  {/each}
                </div>
              </div>
            {/if}

            <!-- Personal Review / Note with Dynamic 150-200 Budget & Non-Destructive Overflow Warning -->
            <div class="flex flex-col gap-1.5 border-t pt-2.5" style="border-color: var(--border);">
              <div class="flex items-center justify-between gap-2">
                <label for="flex-personal-note" class="text-xs font-semibold">
                  {ft.flexCardPersonalNoteLabel}
                </label>
                <span
                  class="font-mono text-[11px] font-semibold"
                  style="color: {notePreview.isOverflowing ? '#f59e0b' : 'var(--text-muted)'};"
                >
                  {notePreview.charCount}/{notePreview.budget}
                </span>
              </div>
              <textarea
                id="flex-personal-note"
                rows="3"
                bind:value={personalNote}
                placeholder={ft.flexCardPersonalNotePlaceholder}
                class="w-full resize-none rounded-xl border px-3 py-2 text-xs leading-relaxed outline-none"
                style="
                  background-color: var(--surface);
                  border-color: {notePreview.isOverflowing ? '#f59e0b' : 'var(--border)'};
                  color: var(--text);
                "
              ></textarea>
              {#if notePreview.isOverflowing}
                <div
                  role="alert"
                  class="flex items-start gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-medium"
                  style="background-color: rgba(245, 158, 11, 0.12); border-color: rgba(245, 158, 11, 0.36); color: #d97706;"
                >
                  <AlertTriangle size={13} class="mt-0.5 shrink-0" />
                  <span>
                    {ft.flexCardNoteOverflowWarning(
                      notePreview.overflowChars,
                      notePreview.charCount,
                      notePreview.budget
                    )}
                  </span>
                </div>
              {/if}
            </div>
          </section>
        {/if}

        <!-- Export Format & Compact Resolution Preset Selector -->
        <section
          class="flex flex-col gap-3 rounded-2xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <div class="flex flex-wrap items-center justify-between gap-2">
            <span class="text-xs font-bold">{ft.flexCardExportFormatLabel}</span>
          </div>

          <div class="grid gap-1.5 {gifAllowed ? 'grid-cols-2' : 'grid-cols-1'}">
            <button
              type="button"
              use:pressable
              onclick={() => {
                exportFormat = "png";
              }}
              class="inline-flex min-h-[36px] items-center justify-center gap-1.5 rounded-xl border px-3 text-xs font-semibold"
              style="
                border-color: {effectiveExportFormat === 'png' ? 'var(--accent)' : 'var(--border)'};
                background-color: {effectiveExportFormat === 'png' ? 'var(--accent-soft)' : 'var(--surface)'};
                color: {effectiveExportFormat === 'png' ? 'var(--accent)' : 'var(--text)'};
              "
            >
              <ImageIcon size={14} />
              <span>{ft.flexCardExportStaticLabel}</span>
            </button>

            {#if gifAllowed}
              <button
                type="button"
                use:pressable
                onclick={() => {
                  exportFormat = "gif";
                }}
                class="inline-flex min-h-[36px] items-center justify-center gap-1.5 rounded-xl border px-3 text-xs font-semibold"
                style="
                  border-color: {effectiveExportFormat === 'gif' ? 'var(--accent)' : 'var(--border)'};
                  background-color: {effectiveExportFormat === 'gif' ? 'var(--accent-soft)' : 'var(--surface)'};
                  color: {effectiveExportFormat === 'gif' ? 'var(--accent)' : 'var(--text)'};
                "
              >
                <Film size={14} />
                <span>{ft.flexCardExportGifLabel}</span>
              </button>
            {/if}
          </div>

          <div class="flex flex-col gap-1.5">
            <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
              {ft.flexCardResolutionLabel}
            </span>
            {#if effectiveExportFormat === "png"}
              <div class="grid grid-cols-4 gap-1.5">
                {#each FLEX_STATIC_PRESETS as preset (preset)}
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      staticPreset = preset;
                    }}
                    class="min-h-[32px] rounded-lg border px-2 text-xs font-semibold"
                    style="
                      border-color: {staticPreset === preset ? 'var(--accent)' : 'var(--border)'};
                      background-color: {staticPreset === preset ? 'var(--accent)' : 'var(--surface)'};
                      color: {staticPreset === preset ? 'var(--accent-fg, #fff)' : 'var(--text)'};
                    "
                  >
                    {preset}
                  </button>
                {/each}
              </div>
            {:else}
              <div class="grid grid-cols-2 gap-1.5">
                {#each FLEX_GIF_PRESETS as preset (preset)}
                  <button
                    type="button"
                    use:pressable
                    onclick={() => {
                      gifPreset = preset;
                    }}
                    class="min-h-[32px] rounded-lg border px-2 text-xs font-semibold"
                    style="
                      border-color: {gifPreset === preset ? 'var(--accent)' : 'var(--border)'};
                      background-color: {gifPreset === preset ? 'var(--accent)' : 'var(--surface)'};
                      color: {gifPreset === preset ? 'var(--accent-fg, #fff)' : 'var(--text)'};
                    "
                  >
                    {preset}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        </section>
      </div>
    </div>

    <!-- Fixed Bottom Action Bar (Save is ALWAYS enabled & non-toggleable; Copy to Clipboard alongside) -->
    <div
      class="flex shrink-0 items-center justify-between gap-2.5 border-t px-4 py-3 sm:px-5"
      style="
        background-color: var(--surface);
        border-color: var(--border);
        padding-bottom: max(0.75rem, var(--safe-bottom));
      "
    >
      <div class="hidden min-w-0 items-center gap-2 text-xs sm:flex" style="color: var(--text-muted);">
        {#if exportingAction !== null}
          <LatticeLoader size="xs" tone="inherit" inline />
          <span class="truncate font-medium">{exportStatusLabel}</span>
        {:else}
          <span class="truncate font-medium">
            {effectiveExportFormat === "gif"
              ? `${ft.flexCardExportGifLabel} · ${gifPreset}`
              : `${ft.flexCardExportStaticLabel} · ${staticPreset}`}
          </span>
        {/if}
      </div>

      <div class="grid w-full grid-cols-3 items-stretch gap-2 sm:flex sm:w-auto sm:items-center sm:justify-end">
        <button
          type="button"
          use:pressable
          disabled={exportingAction !== null}
          onclick={() => void handleExportAction("copy")}
          title={ft.flexCardCopyBtn}
          aria-label={ft.flexCardCopyBtn}
          class="btn-3d btn-3d-surface inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-2.5 text-xs font-semibold disabled:opacity-50 sm:px-4"
        >
          {#if exportingAction === "copy"}
            <LatticeLoader size="xs" tone="inherit" inline />
          {:else}
            <Copy size={15} class="shrink-0" />
          {/if}
          <span class="truncate">{ft.flexCardCopyBtn}</span>
        </button>

        <button
          type="button"
          use:pressable
          disabled={exportingAction !== null}
          onclick={() => void handleExportAction("share")}
          class="btn-3d btn-3d-surface inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-2.5 text-xs font-semibold disabled:opacity-50 sm:px-4"
        >
          {#if exportingAction === "share"}
            <LatticeLoader size="xs" tone="inherit" inline />
          {:else}
            <Share2 size={15} class="shrink-0" />
          {/if}
          <span class="truncate">{ft.flexCardShareBtn}</span>
        </button>

        <button
          type="button"
          use:pressable
          disabled={exportingAction !== null}
          onclick={() => void handleExportAction("save")}
          class="btn-3d btn-3d-accent inline-flex min-h-[42px] items-center justify-center gap-1.5 rounded-xl px-2.5 text-xs font-semibold disabled:opacity-50 sm:px-5"
        >
          {#if exportingAction === "save"}
            <LatticeLoader size="xs" tone="inherit" inline />
          {:else}
            <Download size={15} class="shrink-0" />
          {/if}
          <span class="truncate">{ft.flexCardSaveBtn}</span>
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .flex-radiant-orb {
    position: absolute;
    pointer-events: none;
    transform-origin: center center;
  }

  .flex-radiant-orb-a {
    width: 135%;
    height: 115%;
    left: -34%;
    top: -32%;
    animation: flex-radiant-orbit-a 7.2s linear infinite;
  }

  .flex-radiant-orb-b {
    width: 140%;
    height: 120%;
    right: -36%;
    bottom: -34%;
    animation: flex-radiant-orbit-b 8.6s linear infinite;
  }

  .flex-radiant-wash {
    width: 150%;
    height: 150%;
    left: -25%;
    top: -25%;
    animation: flex-radiant-wash-spin 13.5s linear infinite;
  }

  @keyframes flex-radiant-orbit-a {
    0% {
      transform: translate3d(0%, 0%, 0) rotate(0deg) scale(1);
    }
    25% {
      transform: translate3d(16%, 9%, 0) rotate(90deg) scale(1.08);
    }
    50% {
      transform: translate3d(8%, 18%, 0) rotate(180deg) scale(0.96);
    }
    75% {
      transform: translate3d(-10%, 10%, 0) rotate(270deg) scale(1.06);
    }
    100% {
      transform: translate3d(0%, 0%, 0) rotate(360deg) scale(1);
    }
  }

  @keyframes flex-radiant-orbit-b {
    0% {
      transform: translate3d(0%, 0%, 0) rotate(0deg) scale(1);
    }
    25% {
      transform: translate3d(-15%, -10%, 0) rotate(-90deg) scale(1.09);
    }
    50% {
      transform: translate3d(-6%, -18%, 0) rotate(-180deg) scale(0.95);
    }
    75% {
      transform: translate3d(11%, -9%, 0) rotate(-270deg) scale(1.05);
    }
    100% {
      transform: translate3d(0%, 0%, 0) rotate(-360deg) scale(1);
    }
  }

  @keyframes flex-radiant-wash-spin {
    0% {
      transform: translate3d(0%, 0%, 0) rotate(0deg) scale(1.14);
    }
    50% {
      transform: translate3d(0%, 0%, 0) rotate(180deg) scale(1.22);
    }
    100% {
      transform: translate3d(0%, 0%, 0) rotate(360deg) scale(1.14);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .flex-radiant-orb-a,
    .flex-radiant-orb-b,
    .flex-radiant-wash {
      animation: none !important;
      transform: translate3d(0%, 0%, 0) scale(1);
    }
  }
</style>
