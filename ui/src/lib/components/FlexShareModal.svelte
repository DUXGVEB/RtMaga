<script lang="ts">
  import {
    Copy,
    Download,
    Image as ImageIcon,
    RotateCcw,
    Share2,
    SlidersHorizontal,
    Sparkles,
    Trash2,
    Upload,
    User,
    X,
  } from "lucide-svelte";
  import { onDestroy, onMount, untrack } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../api";
  import { sanitizeTagList } from "../tagSanitizer";
  import { router } from "../stores/router.svelte";
  import {
    DEFAULT_FLEX_SURFACE_PALETTE,
    FLEX_CARD_ASPECT_RATIOS,
    FLEX_COMMENT_MAX_CHARS,
    FLEX_STATIC_PRESETS,
    buildFlexCardFilename,
    clampNumber,
    extractDarkSurfacePaletteFromRgba,
    packMediaBinaryEnvelope,
    renderFlexCardToContext,
    resolveFlexCardRenderState,
    resolveFlexCardStrings,
    resolvePreviewDimensions,
    resolveStaticDimensions,
    type FlexCardAspectRatio,
    type FlexCardComposerState,
    type FlexCardDictionary,
    type FlexCardRenderPayload,
    type FlexCardStaticPreset,
    type FlexCardSurfacePalette,
  } from "../flexCard";
  import {
    FLEX_MORPH_SPRING,
    FLEX_TILT_MAX_DEG,
    FLEX_TILT_SPRING,
    FLEX_UNDERLYING_MAX_SCRIM_OPACITY,
    computeFlipMorphTransform,
    computePointerTiltTarget,
    computeSpecularGlare,
    createGyroTiltState,
    formatCardTiltTransformCss,
    stepGyroTilt,
    stepSpring,
    type GyroTiltState,
    type RectLike,
    type SpringState,
  } from "../flexCardMotion";
  import { prefersReducedMotion, pressable } from "../motion";
  import { deviceEnv } from "../stores/deviceEnv.svelte";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { FlexWorkerRequest, FlexWorkerResponse } from "../workers/flexCardWorker";
  import FlexCard from "./FlexCard.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";
  import ToggleSwitch from "./ToggleSwitch.svelte";

  const AVATAR_STORAGE_KEY = "rtmaga.flexCard.avatarDataUrl";

  let {
    title,
    coverToken = null,
    tags = [],
    totalChapters = 0,
    chaptersRead = 0,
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
  const cleanTags = $derived(sanitizeTagList(tags));
  const activeAccentHex = $derived(settingsStore.value.ui.darkAccent || "#f43f5e");

  // Composer state (unified dark surface, zero color picker, zero GIF mode)
  let aspectRatio = $state<FlexCardAspectRatio>("4:3");
  let shadowEnabled = $state<boolean>(true);
  let selectedTags = $state<string[]>([]);
  let personalNote = $state<string>("");
  let staticPreset = $state<FlexCardStaticPreset>("1080p");

  // Cohesive dark surface tint derived automatically from cover artwork
  let surfacePalette = $state<FlexCardSurfacePalette>({ ...DEFAULT_FLEX_SURFACE_PALETTE });

  // Cover framing & optional custom cover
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
  let coverFileInputEl = $state<HTMLInputElement | null>(null);

  // Optional local circular user avatar (persisted across cards; clean silhouette fallback when unset)
  let avatarDataUrl = $state<string | null>(null);
  let avatarFileInputEl = $state<HTMLInputElement | null>(null);

  // Export state
  let exportingAction = $state<"save" | "copy" | "share" | null>(null);
  let exportStatusLabel = $state<string>("");
  let viewportWidth = $state<number>(typeof window !== "undefined" ? window.innerWidth : 412);

  // Worker lifecycle (PNG-only OffscreenCanvas worker)
  const WORKER_IDLE_TIMEOUT_MS = 5000;
  let activeWorker: Worker | null = null;
  let workerSeq = 0;
  let workerIdleTimer: number | null = null;
  let pendingWorkerCancel: ((reason: string) => void) | null = null;
  let coverFetchAbort: AbortController | null = null;
  let resizeMeasureRaf: number | null = null;
  let destroyed = false;

  // Motion DOM refs & spring state
  let modalBackdropEl = $state<HTMLDivElement | null>(null);
  let modalSheetEl = $state<HTMLDivElement | null>(null);
  let controlsPaneEl = $state<HTMLDivElement | null>(null);
  let cardSurfaceEl = $state<HTMLDivElement | null>(null);
  let glareOverlayEl = $state<HTMLDivElement | null>(null);

  let internalClosing = $state<boolean>(false);
  let reducedMotion = $state<boolean>(prefersReducedMotion());

  const effectiveOpen = $derived(open && !internalClosing);
  const tiltAllowed = $derived(
    effectiveOpen && !reducedMotion && !draggingCover && exportingAction === null
  );

  // FLIP open/close spring
  let morphSpring: SpringState = { value: 0, velocity: 0 };
  let morphTarget = 1;
  let morphRafId: number | null = null;
  let morphLastTime = 0;
  let morphMounted = false;
  let measuredTargetRect: RectLike | null = null;
  let measuredTargetRadius = 16;
  let closedNotified = false;

  // 3D tilt + specular glare spring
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

  const activeCoverUrl = $derived(
    useCustomCover && customCoverBlobUrl
      ? customCoverBlobUrl
      : (originalCoverBlobUrl ?? (coverToken && !coverError ? imgProxyUrl(coverToken) : null))
  );

  const previewDims = $derived(
    resolvePreviewDimensions(aspectRatio, Math.min(420, Math.max(220, viewportWidth - 40)), 430)
  );

  const composerState = $derived<FlexCardComposerState>({
    title,
    aspectRatio,
    shadowEnabled,
    selectedTags,
    totalChapters,
    chaptersRead,
    personalNote,
    coverTransform: {
      zoom: coverZoom,
      panX: coverPanX,
      panY: coverPanY,
    },
    surfacePalette,
    accentHex: activeAccentHex,
  });

  const resolvedPreviewState = $derived(resolveFlexCardRenderState(composerState));

  async function sampleCoverSurfaceTint(blob: Blob) {
    let bitmap: ImageBitmap | null = null;
    let scratch: HTMLCanvasElement | null = null;
    try {
      bitmap = await createImageBitmap(blob);
      if (destroyed) return;
      const sampleSize = 24;
      scratch = document.createElement("canvas");
      scratch.width = sampleSize;
      scratch.height = sampleSize;
      const ctx = scratch.getContext("2d", { willReadFrequently: true });
      if (!ctx) return;
      ctx.drawImage(bitmap, 0, 0, sampleSize, sampleSize);
      const data = ctx.getImageData(0, 0, sampleSize, sampleSize).data;
      if (destroyed) return;
      surfacePalette = extractDarkSurfacePaletteFromRgba(
        data,
        sampleSize,
        sampleSize,
        activeAccentHex
      );
    } catch {
      // Keep default dark obsidian surface on decode failure.
    } finally {
      closeBitmapSafely(bitmap);
      bitmap = null;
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
      await sampleCoverSurfaceTint(blob);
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
    void sampleCoverSurfaceTint(file);
  }

  async function handleAvatarPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;

    let bitmap: ImageBitmap | null = null;
    let canvas: HTMLCanvasElement | null = null;
    try {
      bitmap = await createImageBitmap(file);
      if (destroyed) return;
      const target = 256;
      const minSide = Math.min(bitmap.width, bitmap.height);
      const sx = (bitmap.width - minSide) / 2;
      const sy = (bitmap.height - minSide) / 2;
      canvas = document.createElement("canvas");
      canvas.width = target;
      canvas.height = target;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(bitmap, sx, sy, minSide, minSide, 0, 0, target, target);
      const dataUrl = canvas.toDataURL("image/png");
      avatarDataUrl = dataUrl;
      try {
        localStorage.setItem(AVATAR_STORAGE_KEY, dataUrl);
      } catch {
        // Storage quota exceeded; keep in-memory for current session.
      }
    } catch {
      // Ignore invalid image file.
    } finally {
      closeBitmapSafely(bitmap);
      bitmap = null;
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
        canvas = null;
      }
    }
  }

  function clearAvatar() {
    avatarDataUrl = null;
    try {
      localStorage.removeItem(AVATAR_STORAGE_KEY);
    } catch {
      // Ignore storage access errors.
    }
  }

  async function resolveAvatarBlob(): Promise<Blob | null> {
    if (!avatarDataUrl) return null;
    try {
      const res = await fetch(avatarDataUrl);
      if (!res.ok) return null;
      return await res.blob();
    } catch {
      return null;
    }
  }

  function resetCoverFraming() {
    coverZoom = 1;
    coverPanX = 0;
    coverPanY = 0;
  }

  function toggleTag(tag: string) {
    if (selectedTags.includes(tag)) {
      selectedTags = selectedTags.filter((item) => item !== tag);
    } else if (selectedTags.length < 12) {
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
    payload: FlexCardRenderPayload,
    coverBlob: Blob | null,
    avatarBlob: Blob | null
  ): Promise<FlexWorkerResponse> {
    if (destroyed || !effectiveOpen) {
      throw new Error("Flex Card export cancelled");
    }

    const worker = getOrCreateWorker();
    if (!worker) {
      return runMainThreadFallback(payload, coverBlob, avatarBlob);
    }

    let coverBytes: ArrayBuffer | null = null;
    let avatarBytes: ArrayBuffer | null = null;
    try {
      if (coverBlob) {
        coverBytes = await coverBlob.arrayBuffer();
      }
      if (avatarBlob) {
        avatarBytes = await avatarBlob.arrayBuffer();
      }
      if (destroyed || !effectiveOpen) {
        coverBytes = null;
        avatarBytes = null;
        throw new Error("Flex Card export cancelled");
      }

      const id = ++workerSeq;
      const transfer: Transferable[] = [];
      if (coverBytes) transfer.push(coverBytes);
      if (avatarBytes) transfer.push(avatarBytes);
      const req: FlexWorkerRequest = {
        id,
        kind: "render-static",
        payload,
        coverBytes,
        coverMimeType: coverBlob?.type || null,
        avatarBytes,
        avatarMimeType: avatarBlob?.type || null,
      };

      coverBytes = null;
      avatarBytes = null;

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
      avatarBytes = null;
      terminateActiveWorker();
      if (destroyed || !effectiveOpen) {
        throw err instanceof Error ? err : new Error("Flex Card export cancelled");
      }
      return runMainThreadFallback(payload, coverBlob, avatarBlob);
    }
  }

  async function runMainThreadFallback(
    payload: FlexCardRenderPayload,
    coverBlob: Blob | null,
    avatarBlob: Blob | null
  ): Promise<FlexWorkerResponse> {
    let coverBitmap: ImageBitmap | null = null;
    let avatarBitmap: ImageBitmap | null = null;
    let canvas: HTMLCanvasElement | null = null;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      if (destroyed || !effectiveOpen) {
        return { id: 0, ok: false, error: "Flex Card export cancelled" };
      }
      if (coverBlob) {
        coverBitmap = await createImageBitmap(coverBlob);
      }
      if (avatarBlob) {
        try {
          avatarBitmap = await createImageBitmap(avatarBlob);
        } catch {
          avatarBitmap = null;
        }
      }
      if (destroyed || !effectiveOpen) {
        return { id: 0, ok: false, error: "Flex Card export cancelled" };
      }
      canvas = document.createElement("canvas");
      canvas.width = payload.width;
      canvas.height = payload.height;
      ctx = canvas.getContext("2d");
      if (!ctx) {
        return { id: 0, ok: false, error: "Canvas 2D context unavailable" };
      }

      renderFlexCardToContext(ctx, coverBitmap, payload, avatarBitmap);
      closeBitmapSafely(coverBitmap);
      coverBitmap = null;
      closeBitmapSafely(avatarBitmap);
      avatarBitmap = null;

      let pngBlob: Blob | null = await new Promise<Blob | null>((resolve) =>
        canvas?.toBlob(resolve, "image/png")
      );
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
    } catch (err) {
      return {
        id: 0,
        ok: false,
        error: err instanceof Error ? err.message : String(err),
      };
    } finally {
      closeBitmapSafely(coverBitmap);
      coverBitmap = null;
      closeBitmapSafely(avatarBitmap);
      avatarBitmap = null;
      ctx = null;
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
        canvas = null;
      }
    }
  }

  async function renderStaticPngBytes(): Promise<{
    bytes: Uint8Array;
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
    const exportAvatarBlob =
      resolvedPreviewState.personalNote.length > 0 ? await resolveAvatarBlob() : null;

    exportStatusLabel = ft.flexCardExportingStatic;
    const resolved = resolveFlexCardRenderState(composerState);
    const dims = resolveStaticDimensions(aspectRatio, staticPreset);
    const isHeavyStatic = staticPreset === "2K" || staticPreset === "4K";
    const payload: FlexCardRenderPayload = {
      resolved,
      width: dims.width,
      height: dims.height,
    };

    let workerRes: FlexWorkerResponse | null = await runWorkerRender(
      payload,
      exportCoverBlob,
      exportAvatarBlob
    );
    if (!workerRes.ok) {
      const message = workerRes.error;
      workerRes = null;
      throw new Error(message);
    }
    const pngBytes = new Uint8Array(workerRes.pngBuffer);
    workerRes = null;
    return {
      bytes: pngBytes,
      fileName: buildFlexCardFilename(title),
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
      const { bytes, fileName, isHeavyExport } = await renderStaticPngBytes();
      mediaBytes = bytes;
      shouldTerminateWorkerNow = isHeavyExport;

      if (destroyed || !effectiveOpen) {
        shouldTerminateWorkerNow = true;
        return;
      }

      if (action === "share" && !deviceEnv.isAndroid) {
        if (typeof navigator !== "undefined" && typeof navigator.share === "function") {
          const shareCopy = new Uint8Array(mediaBytes);
          const shareFile = new File([shareCopy], fileName, { type: "image/png" });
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
            }
          }
        }
      }

      envelope = packMediaBinaryEnvelope(fileName, "image/png", mediaBytes);
      mediaBytes = null;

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

    const glare = computeSpecularGlare(rx, ry, FLEX_TILT_MAX_DEG, false);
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
        // Sensor permission denied or unavailable.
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

  $effect(() => {
    const target = effectiveOpen ? 1 : 0;
    if (!morphMounted) return;
    if (target === 0) {
      pointerHoveringCard = false;
      setTiltTarget(0, 0, reducedMotion);
      terminateActiveWorker("Flex Card modal closed");
    }
    driveMorphTarget(target);
  });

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
    selectedTags = cleanTags.slice(0, 6);
    try {
      const savedAvatar = localStorage.getItem(AVATAR_STORAGE_KEY);
      if (savedAvatar && savedAvatar.startsWith("data:image/")) {
        avatarDataUrl = savedAvatar;
      }
    } catch {
      // Ignore storage read errors.
    }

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

    return () => {
      unregisterBack();
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKeydown, { capture: true });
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

    <!-- Main Composer Body (Unified FlexCard Preview + Controls) -->
    <div class="grid min-h-0 flex-1 grid-cols-1 overflow-y-auto overscroll-contain lg:grid-cols-[minmax(340px,460px)_1fr] lg:overflow-hidden">
      <!-- Live Unified Flex Card Preview Pane -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        onpointerdown={maybeRequestGyroPermissionOnTouch}
        class="flex flex-col items-center justify-center gap-3 border-b px-4 py-5 lg:overflow-y-auto lg:border-r lg:border-b-0 lg:px-6"
        style="background-color: var(--surface-subtle); border-color: var(--border);"
      >
        <FlexCard
          resolved={resolvedPreviewState}
          width={previewDims.width}
          height={previewDims.height}
          coverUrl={activeCoverUrl}
          avatarUrl={avatarDataUrl}
          {coverLoading}
          coverError={coverError && Boolean(coverToken)}
          retryCoverLabel={ft.flexCardRetryCover}
          interactive={true}
          {draggingCover}
          bind:surfaceEl={cardSurfaceEl}
          bind:coverBoxEl={coverBoxEl}
          bind:coverImgEl={previewCoverImgEl}
          bind:glareOverlayEl={glareOverlayEl}
          onCoverLoad={() => {
            coverError = false;
            if (!useCustomCover && !originalCoverBlob && previewCoverImgEl) {
              void captureImgElementBlob(previewCoverImgEl).then((captured) => {
                if (captured && !originalCoverBlob && !destroyed) {
                  originalCoverBlob = captured;
                  void sampleCoverSurfaceTint(captured);
                }
              });
            }
          }}
          onCoverError={() => {
            if (!useCustomCover && !originalCoverBlobUrl) {
              coverError = true;
            }
          }}
          onRetryCover={() => {
            if (coverToken) void loadOriginalCover(coverToken);
          }}
          {onCoverPointerDown}
          {onCoverPointerMove}
          {onCoverPointerUp}
          {onCardPointerEnter}
          {onCardPointerMove}
          {onCardPointerLeave}
        />
      </div>

      <!-- Scrollable Controls Pane -->
      <div
        bind:this={controlsPaneEl}
        class="flex flex-col gap-4 p-4 sm:p-5 lg:overflow-y-auto lg:overscroll-contain"
      >
        <!-- Aspect Ratio (4 Ratio Groups / 7 Ratios) & Shadow Toggle -->
        <section
          class="flex flex-col gap-3 rounded-2xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <div class="flex flex-col gap-1.5">
            <span class="text-[11px] font-semibold uppercase tracking-wide" style="color: var(--text-muted);">
              {ft.flexCardAspectRatioLabel}
            </span>
            <div class="grid grid-cols-4 gap-1.5 sm:grid-cols-7">
              {#each FLEX_CARD_ASPECT_RATIOS as ratio (ratio)}
                <button
                  type="button"
                  use:pressable
                  aria-pressed={aspectRatio === ratio}
                  onclick={() => {
                    aspectRatio = ratio;
                  }}
                  class="min-h-[34px] rounded-lg border px-2 text-xs font-semibold transition-colors"
                  style="
                    border-color: {aspectRatio === ratio ? 'var(--accent)' : 'var(--border)'};
                    background-color: {aspectRatio === ratio ? 'var(--accent)' : 'var(--surface)'};
                    color: {aspectRatio === ratio ? 'var(--accent-fg, #fff)' : 'var(--text)'};
                  "
                >
                  {ratio}
                </button>
              {/each}
            </div>
          </div>

          <div
            class="flex items-center justify-between gap-3 border-t pt-2.5"
            style="border-color: var(--border);"
          >
            <span class="text-xs font-semibold">{ft.flexCardDropShadowToggle}</span>
            <ToggleSwitch
              checked={shadowEnabled}
              ariaLabel={ft.flexCardDropShadowToggle}
              size="sm"
              onchange={(next) => {
                shadowEnabled = next;
              }}
            />
          </div>
        </section>

        <!-- Cover Replacement & Focal Framing -->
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
                bind:this={coverFileInputEl}
                type="file"
                accept="image/*"
                class="hidden"
                onchange={handleCustomCoverPicked}
              />
              <button
                type="button"
                use:pressable
                onclick={() => coverFileInputEl?.click()}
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

        <!-- Tags, Personal Review & Circular Reviewer Avatar -->
        <section
          class="flex flex-col gap-3 rounded-2xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <div class="flex items-center gap-1.5 text-xs font-bold">
            <SlidersHorizontal size={14} style="color: var(--accent);" />
            <span>{ft.flexCardFieldsSectionLabel}</span>
          </div>

          {#if cleanTags.length > 0}
            <div class="flex flex-col gap-1.5">
              <span class="text-[11px] font-semibold" style="color: var(--text-muted);">
                {ft.flexCardTagsLabel} ({selectedTags.length}/{Math.min(cleanTags.length, 12)})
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

          <div
            class="flex flex-col gap-2 border-t pt-2.5"
            style="border-color: var(--border);"
          >
            <div class="flex items-center justify-between gap-2">
              <label for="flex-personal-note" class="text-xs font-semibold">
                {ft.flexCardPersonalNoteLabel}
              </label>
              <span class="font-mono text-[11px] font-semibold" style="color: var(--text-muted);">
                {Array.from(personalNote).length}/{FLEX_COMMENT_MAX_CHARS}
              </span>
            </div>
            <textarea
              id="flex-personal-note"
              rows="2"
              maxlength={FLEX_COMMENT_MAX_CHARS}
              bind:value={personalNote}
              placeholder={ft.flexCardPersonalNotePlaceholder}
              class="w-full resize-none rounded-xl border px-3 py-2 text-xs leading-relaxed outline-none"
              style="
                background-color: var(--surface);
                border-color: var(--border);
                color: var(--text);
              "
            ></textarea>

            <!-- Optional Circular Avatar Picker (persisted locally) -->
            <div class="flex flex-wrap items-center justify-between gap-2 pt-1">
              <div class="flex items-center gap-2">
                <div
                  class="flex h-7 w-7 shrink-0 items-center justify-center overflow-hidden rounded-full border"
                  style="border-color: var(--border-strong); background-color: var(--surface);"
                >
                  {#if avatarDataUrl}
                    <img src={avatarDataUrl} alt="" class="h-full w-full object-cover" />
                  {:else}
                    <User size={14} style="color: var(--text-muted);" />
                  {/if}
                </div>
                <span class="text-xs font-medium">{ft.flexCardAvatarLabel}</span>
              </div>
              <div class="flex items-center gap-1.5">
                <input
                  bind:this={avatarFileInputEl}
                  type="file"
                  accept="image/*"
                  class="hidden"
                  onchange={handleAvatarPicked}
                />
                <button
                  type="button"
                  use:pressable
                  onclick={() => avatarFileInputEl?.click()}
                  class="btn-3d btn-3d-surface inline-flex min-h-[28px] items-center gap-1 rounded-lg px-2.5 text-[11px] font-semibold"
                >
                  <Upload size={11} />
                  <span>{ft.flexCardAvatarUploadBtn}</span>
                </button>
                {#if avatarDataUrl}
                  <button
                    type="button"
                    use:pressable
                    onclick={clearAvatar}
                    class="btn-3d btn-3d-subtle inline-flex min-h-[28px] items-center gap-1 rounded-lg px-2 text-[11px] font-medium"
                  >
                    <Trash2 size={11} />
                    <span>{ft.flexCardAvatarClearBtn}</span>
                  </button>
                {/if}
              </div>
            </div>
          </div>
        </section>

        <!-- Static PNG Quality Selector -->
        <section
          class="flex flex-col gap-2 rounded-2xl border p-3.5"
          style="background-color: var(--surface-subtle); border-color: var(--border);"
        >
          <span class="text-[11px] font-semibold uppercase tracking-wide" style="color: var(--text-muted);">
            {ft.flexCardResolutionLabel}
          </span>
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
        </section>
      </div>
    </div>

    <!-- Fixed Bottom Action Bar -->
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
          <span class="truncate font-medium">PNG · {aspectRatio} · {staticPreset}</span>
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
