<script module lang="ts">
  import type { FlexCardSurfacePalette } from "../flexCard";

  const coverPaletteCache = new Map<string, FlexCardSurfacePalette>();
  const MAX_COVER_PALETTE_CACHE = 32;
</script>

<script lang="ts">
  import { Check, Download, X } from "lucide-svelte";
  import { onDestroy, onMount, untrack } from "svelte";
  import { api, formatAppError, imgProxyUrl } from "../api";
  import { sanitizeTagList } from "../tagSanitizer";
  import { router } from "../stores/router.svelte";
  import {
    DEFAULT_FLEX_SURFACE_PALETTE,
    FLEX_CARD_COLOR_PALETTE,
    FLEX_COMMENT_MAX_CHARS,
    FLEX_REVIEWER_NAME_MAX_CHARS,
    buildFlexCardFilename,
    clampNumber,
    computeFlexCardLayout,
    extractDarkSurfacePaletteFromRgba,
    packMediaBinaryEnvelope,
    renderFlexCardToContext,
    resolveFlexCardRenderState,
    resolveFlexCardStrings,
    resolvePreviewDimensions,
    resolveStaticDimensions,
    sanitizeReviewerName,
    splitGraphemes,
    type FlexCardAspectRatio,
    type FlexCardComposerState,
    type FlexCardCoverPlacement,
    type FlexCardDictionary,
    type FlexCardInfoBgMode,
    type FlexCardRenderPayload,
    type FlexCardStaticPreset,
  } from "../flexCard";
  import {
    createDynamicIslandState,
    createSettledDynamicIslandFrame,
    stepDynamicIsland,
    type DynamicIslandState,
    type DynamicIslandStepResult,
    type RectLike,
  } from "../flexCardMotion";
  import { prefersReducedMotion, pressable } from "../motion";
  import { bodyPortal } from "../portal";
  import { settingsStore } from "../stores/settings.svelte";
  import { toasts } from "../stores/toast.svelte";
  import type { FlexWorkerRequest, FlexWorkerResponse } from "../workers/flexCardWorker";
  import FlexCard from "./FlexCard.svelte";
  import FlexEditorBottomSheet, { type FlexEditorSheetKind } from "./FlexEditorBottomSheet.svelte";
  import LatticeLoader from "./LatticeLoader.svelte";
  import MetaballSilhouetteCanvas from "./MetaballSilhouetteCanvas.svelte";

  const AVATAR_STORAGE_KEY = "rtmaga.flexCard.avatarDataUrl";
  const REVIEWER_NAME_STORAGE_KEY = "rtmaga.flexCard.reviewerName";
  const SHOW_REVIEWER_NAME_STORAGE_KEY = "rtmaga.flexCard.showReviewerName";
  const SAVE_CHECKMARK_MS = 1500;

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

  // Composer state
  let aspectRatio = $state<FlexCardAspectRatio>("4:3");
  let shadowEnabled = $state<boolean>(true);
  let infoBgMode = $state<FlexCardInfoBgMode>("blur");
  let infoBgColor = $state<string>(FLEX_CARD_COLOR_PALETTE[0]);
  let selectedTags = $state<string[]>([]);
  let personalNote = $state<string>("");
  let reviewerName = $state<string>("");
  let showReviewerName = $state<boolean>(false);
  let staticPreset = $state<FlexCardStaticPreset>("1080p");
  let coverPlacement = $state<FlexCardCoverPlacement>("start");
  let surfacePalette = $state<FlexCardSurfacePalette>({ ...DEFAULT_FLEX_SURFACE_PALETTE });

  // Cover & framing state
  let originalCoverBlob = $state<Blob | null>(null);
  let originalCoverBlobUrl = $state<string | null>(null);
  let coverLoading = $state<boolean>(false);
  let coverError = $state<boolean>(false);
  let loadedCoverToken = $state<string | null>(null);
  let previewCoverImgEl = $state<HTMLImageElement | null>(null);
  let coverZoom = $state<number>(1.0);
  let coverPanX = $state<number>(0);
  let coverPanY = $state<number>(0);
  let avatarDataUrl = $state<string | null>(null);

  // Contextual bottom sheet & export state
  let activeSheet = $state<FlexEditorSheetKind | null>(null);
  let sheetMetrics = $state<{ heightPx: number; keyboardInsetPx: number }>({
    heightPx: 0,
    keyboardInsetPx: 0,
  });
  let isExporting = $state<boolean>(false);
  let saveSuccess = $state<boolean>(false);
  let saveSuccessTimer: number | null = null;
  let exportFeedback = $state<{ kind: "idle" | "saving" | "success" | "error"; message: string }>({
    kind: "idle",
    message: "",
  });

  let viewportWidth = $state<number>(typeof window !== "undefined" ? window.innerWidth : 412);
  let viewportHeight = $state<number>(typeof window !== "undefined" ? window.innerHeight : 820);

  // Worker lifecycle
  const WORKER_IDLE_TIMEOUT_MS = 5000;
  let activeWorker: Worker | null = null;
  let workerSeq = 0;
  let workerIdleTimer: number | null = null;
  let pendingWorkerCancel: ((reason: string) => void) | null = null;
  let coverFetchAbort: AbortController | null = null;
  let destroyed = false;

  // Dynamic Island 3-pass animation state
  let internalClosing = $state<boolean>(false);
  let reducedMotion = $state<boolean>(prefersReducedMotion());
  const effectiveOpen = $derived(open && !internalClosing);

  let islandState: DynamicIslandState = createDynamicIslandState(false);
  let islandFrame = $state<DynamicIslandStepResult>(
    createSettledDynamicIslandFrame(
      false,
      null,
      { left: 20, top: 180, width: 320, height: 240 },
      { width: 412, height: 820 }
    )
  );
  let animRafId: number | null = null;
  let animLastTime = 0;
  let animMounted = false;
  let closedNotified = false;

  const activeCoverUrl = $derived(
    coverToken && !coverError ? imgProxyUrl(coverToken) : originalCoverBlobUrl
  );

  const previewMaxWidth = $derived(Math.min(400, Math.max(220, viewportWidth - 36)));
  const previewMaxHeight = $derived(
    Math.min(310, Math.max(180, Math.round(viewportHeight * 0.42)))
  );
  const previewDims = $derived(
    resolvePreviewDimensions(aspectRatio, previewMaxWidth, previewMaxHeight)
  );

  const cardTargetRect = $derived<RectLike>({
    left: Math.round((viewportWidth - previewDims.width) * 0.5),
    top: Math.round((viewportHeight - previewDims.height) * 0.5 - 24),
    width: previewDims.width,
    height: previewDims.height,
  });

  const composerState = $derived<FlexCardComposerState>({
    title,
    aspectRatio,
    shadowEnabled,
    infoBgMode,
    infoBgColor,
    selectedTags,
    totalChapters,
    chaptersRead,
    personalNote,
    reviewerName,
    showReviewerName,
    coverTransform: {
      zoom: coverZoom,
      panX: coverPanX,
      panY: coverPanY,
    },
    coverPlacement,
    surfacePalette,
    accentHex: activeAccentHex,
  });

  const resolvedPreviewState = $derived(resolveFlexCardRenderState(composerState));
  const previewLayout = $derived(
    computeFlexCardLayout(
      previewDims.width,
      previewDims.height,
      aspectRatio,
      shadowEnabled,
      coverPlacement
    )
  );

  const isMorphing = $derived(!islandFrame.state.settled);
  const isCardInteractive = $derived(effectiveOpen && !isExporting && islandFrame.state.settled);

  const proxyCardSurfaceRect = $derived.by<RectLike>(() => {
    const r = islandFrame.pass1.proxyCardRect;
    const ow = Math.max(1, previewDims.width);
    const oh = Math.max(1, previewDims.height);
    return {
      left: r.left + r.width * (previewLayout.shadow.padLeft / ow),
      top: r.top + r.height * (previewLayout.shadow.padTop / oh),
      width: r.width * (previewLayout.cardRect.width / ow),
      height: r.height * (previewLayout.cardRect.height / oh),
    };
  });

  const proxyCardSurfaceRadiusPx = $derived(
    Math.max(
      4,
      previewLayout.cardRect.radius *
        Math.min(
          proxyCardSurfaceRect.width / Math.max(1, previewLayout.cardRect.width),
          proxyCardSurfaceRect.height / Math.max(1, previewLayout.cardRect.height)
        )
    )
  );

  const previewFit = $derived(() => {
    const occupiedBottom = sheetMetrics.heightPx + sheetMetrics.keyboardInsetPx;
    if (occupiedBottom <= 0) return { liftY: 0, scale: 1 };
    const safeTop = 12;
    const closeReserve = 40;
    const saveReserve = 62;
    const stackH = closeReserve + previewDims.height + saveReserve;
    const availH = Math.max(140, viewportHeight - safeTop - 12 - occupiedBottom - 16);
    const scale = stackH > availH ? clampNumber(availH / stackH, 0.52, 1) : 1;
    const targetCenterY = safeTop + 12 + availH * 0.5;
    const defaultCenterY = cardTargetRect.top + (previewDims.height + saveReserve - closeReserve) * 0.5;
    return {
      liftY: Math.min(0, targetCenterY - defaultCenterY),
      scale,
    };
  });

  function clearSaveSuccessTimer() {
    if (saveSuccessTimer !== null) {
      window.clearTimeout(saveSuccessTimer);
      saveSuccessTimer = null;
    }
  }

  function triggerSaveCheckmark() {
    clearSaveSuccessTimer();
    saveSuccess = true;
    saveSuccessTimer = window.setTimeout(() => {
      saveSuccessTimer = null;
      if (!destroyed) saveSuccess = false;
    }, SAVE_CHECKMARK_MS);
  }

  function closeBitmapSafely(bitmap: ImageBitmap | null) {
    if (!bitmap) return;
    try {
      bitmap.close();
    } catch {
      // Ignore already-closed ImageBitmap.
    }
  }

  async function sampleCoverSurfaceTint(blob: Blob, token?: string) {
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
      const nextPalette = extractDarkSurfacePaletteFromRgba(
        data,
        sampleSize,
        sampleSize,
        activeAccentHex
      );
      surfacePalette = nextPalette;
      if (token) {
        if (coverPaletteCache.size >= MAX_COVER_PALETTE_CACHE) {
          const oldest = coverPaletteCache.keys().next().value;
          if (oldest !== undefined) coverPaletteCache.delete(oldest);
        }
        coverPaletteCache.set(token, { ...nextPalette });
      }
    } catch {
      // Keep default dark obsidian surface on decode failure.
    } finally {
      closeBitmapSafely(bitmap);
      if (scratch) {
        scratch.width = 0;
        scratch.height = 0;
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
    if (!img || !img.complete || img.naturalWidth <= 0 || img.naturalHeight <= 0) return null;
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
        res = await fetch(imgProxyUrl(token, true, { full: true }), {
          signal: controller.signal,
        }).catch(() => null);
      }
      if (destroyed || controller.signal.aborted) return;
      if (!res || !res.ok) {
        res = await fetch(imgProxyUrl(token), { signal: controller.signal }).catch(() => null);
      }
      if (destroyed || controller.signal.aborted) return;

      let blob: Blob | null = null;
      if (res && res.ok) {
        const fetched = await res.blob().catch(() => null);
        if (fetched && fetched.size > 0) blob = fetched;
      }
      if (destroyed || controller.signal.aborted) return;
      if (!blob) blob = await captureImgElementBlob(previewCoverImgEl);
      if (destroyed || controller.signal.aborted) return;

      if (!blob || blob.size === 0) {
        if (!previewCoverImgEl?.complete || !previewCoverImgEl?.naturalWidth) coverError = true;
        return;
      }
      if (originalCoverBlobUrl) URL.revokeObjectURL(originalCoverBlobUrl);
      originalCoverBlob = blob;
      originalCoverBlobUrl = URL.createObjectURL(blob);
      coverError = false;
      await sampleCoverSurfaceTint(blob, token);
    } finally {
      if (coverFetchAbort === controller) coverFetchAbort = null;
      if (!destroyed) coverLoading = false;
    }
  }

  $effect(() => {
    const tok = coverToken;
    const settledOpen = islandFrame.state.settled && effectiveOpen;
    untrack(() => {
      if (tok && settledOpen && tok !== loadedCoverToken && !destroyed) {
        void loadOriginalCover(tok);
      }
    });
  });

  async function handleAvatarPicked(file: File) {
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
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(bitmap, sx, sy, minSide, minSide, 0, 0, target, target);
      const dataUrl = canvas.toDataURL("image/png");
      avatarDataUrl = dataUrl;
      try {
        localStorage.setItem(AVATAR_STORAGE_KEY, dataUrl);
      } catch {
        // Ignore storage quota errors.
      }
    } catch {
      // Ignore invalid image file.
    } finally {
      closeBitmapSafely(bitmap);
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
      }
    }
  }

  function clearAvatar() {
    avatarDataUrl = null;
    try {
      localStorage.removeItem(AVATAR_STORAGE_KEY);
    } catch {
      // Ignore.
    }
  }

  function updatePersonalNote(raw: string) {
    personalNote = splitGraphemes(raw.normalize("NFC"))
      .slice(0, FLEX_COMMENT_MAX_CHARS)
      .join("");
  }

  function updateReviewerName(raw: string) {
    const clamped = splitGraphemes(raw.normalize("NFC"))
      .slice(0, FLEX_REVIEWER_NAME_MAX_CHARS)
      .join("");
    reviewerName = clamped;
    try {
      localStorage.setItem(REVIEWER_NAME_STORAGE_KEY, sanitizeReviewerName(clamped));
    } catch {
      // Ignore.
    }
  }

  function setShowReviewerName(next: boolean) {
    showReviewerName = next;
    try {
      localStorage.setItem(SHOW_REVIEWER_NAME_STORAGE_KEY, next ? "1" : "0");
    } catch {
      // Ignore.
    }
  }

  function toggleTag(tag: string) {
    if (selectedTags.includes(tag)) {
      selectedTags = selectedTags.filter((item) => item !== tag);
    } else if (selectedTags.length < 18) {
      selectedTags = [...selectedTags, tag];
    }
  }

  async function resolveAvatarBlob(): Promise<Blob | null> {
    if (!avatarDataUrl) return null;
    try {
      const res = await fetch(avatarDataUrl);
      return res.ok ? await res.blob() : null;
    } catch {
      return null;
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
      if (!isExporting) terminateActiveWorker();
    }, WORKER_IDLE_TIMEOUT_MS);
  }

  function getOrCreateWorker(): Worker | null {
    clearWorkerIdleTimer();
    if (typeof Worker === "undefined" || typeof OffscreenCanvas === "undefined") return null;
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

  async function runMainThreadFallback(
    payload: FlexCardRenderPayload,
    coverBlob: Blob | null,
    avatarBlob: Blob | null
  ): Promise<FlexWorkerResponse> {
    let coverBitmap: ImageBitmap | null = null;
    let avatarBitmap: ImageBitmap | null = null;
    let canvas: HTMLCanvasElement | null = null;
    try {
      if (destroyed || !effectiveOpen) return { id: 0, ok: false, error: "Flex Card export cancelled" };
      if (coverBlob) coverBitmap = await createImageBitmap(coverBlob);
      if (avatarBlob) {
        try {
          avatarBitmap = await createImageBitmap(avatarBlob);
        } catch {
          avatarBitmap = null;
        }
      }
      canvas = document.createElement("canvas");
      canvas.width = payload.width;
      canvas.height = payload.height;
      const ctx = canvas.getContext("2d");
      if (!ctx) return { id: 0, ok: false, error: "Canvas 2D context unavailable" };

      renderFlexCardToContext(ctx, coverBitmap, payload, avatarBitmap);
      closeBitmapSafely(coverBitmap);
      coverBitmap = null;
      closeBitmapSafely(avatarBitmap);
      avatarBitmap = null;

      const pngBlob = await new Promise<Blob | null>((resolve) => canvas?.toBlob(resolve, "image/png"));
      canvas.width = 0;
      canvas.height = 0;
      canvas = null;
      if (!pngBlob) return { id: 0, ok: false, error: "Failed to encode static PNG canvas" };
      return { id: 0, ok: true, kind: "render-static", pngBuffer: await pngBlob.arrayBuffer() };
    } catch (err) {
      return { id: 0, ok: false, error: err instanceof Error ? err.message : String(err) };
    } finally {
      closeBitmapSafely(coverBitmap);
      closeBitmapSafely(avatarBitmap);
      if (canvas) {
        canvas.width = 0;
        canvas.height = 0;
      }
    }
  }

  async function runWorkerRender(
    payload: FlexCardRenderPayload,
    coverBlob: Blob | null,
    avatarBlob: Blob | null
  ): Promise<FlexWorkerResponse> {
    const worker = getOrCreateWorker();
    if (!worker) return runMainThreadFallback(payload, coverBlob, avatarBlob);
    try {
      const coverBytes = coverBlob ? await coverBlob.arrayBuffer() : null;
      const avatarBytes = avatarBlob ? await avatarBlob.arrayBuffer() : null;
      if (destroyed || !effectiveOpen) throw new Error("Flex Card export cancelled");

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

      return await new Promise<FlexWorkerResponse>((resolve, reject) => {
        let settled = false;
        const cleanup = () => {
          worker.removeEventListener("message", onMsg);
          worker.removeEventListener("error", onErr);
          worker.removeEventListener("messageerror", onMsgErr);
          if (pendingWorkerCancel === cancelRequest) pendingWorkerCancel = null;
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
      terminateActiveWorker();
      if (destroyed || !effectiveOpen) {
        throw err instanceof Error ? err : new Error("Flex Card export cancelled");
      }
      return runMainThreadFallback(payload, coverBlob, avatarBlob);
    }
  }

  async function handleSaveImage() {
    if (isExporting || destroyed || !effectiveOpen) return;
    activeSheet = null;
    clearSaveSuccessTimer();
    saveSuccess = false;
    isExporting = true;
    exportFeedback = { kind: "saving", message: ft.flexCardExportingStatic };
    let shouldTerminateWorkerNow = false;
    try {
      if (!originalCoverBlob && coverToken) {
        await loadOriginalCover(coverToken);
      }
      const exportCoverBlob = originalCoverBlob ?? (await captureImgElementBlob(previewCoverImgEl));
      const exportAvatarBlob =
        resolvedPreviewState.personalNote.length > 0 ? await resolveAvatarBlob() : null;

      const resolved = resolveFlexCardRenderState(composerState);
      const dims = resolveStaticDimensions(aspectRatio, staticPreset);
      shouldTerminateWorkerNow = staticPreset === "2K" || staticPreset === "4K";
      const payload: FlexCardRenderPayload = { resolved, width: dims.width, height: dims.height };

      const workerRes = await runWorkerRender(payload, exportCoverBlob, exportAvatarBlob);
      if (!workerRes.ok) throw new Error(workerRes.error);
      if (destroyed || !effectiveOpen) return;

      const envelope = packMediaBinaryEnvelope(
        buildFlexCardFilename(title),
        "image/png",
        new Uint8Array(workerRes.pngBuffer)
      );
      if (shouldTerminateWorkerNow) terminateActiveWorker();

      const res = await api.saveFlexCardMedia(envelope);
      if (destroyed) return;
      if (res.cancelled) {
        exportFeedback = { kind: "idle", message: "" };
      } else if (res.saved) {
        triggerSaveCheckmark();
        const msg = ft.flexCardSavedToast(res.fileName);
        exportFeedback = { kind: "success", message: msg };
        toasts.push(msg, "success", 2800);
      } else {
        exportFeedback = { kind: "error", message: ft.flexCardExportErrorToast };
        toasts.push(ft.flexCardExportErrorToast, "error", 3200);
      }
    } catch (err) {
      shouldTerminateWorkerNow = true;
      if (!destroyed && effectiveOpen) {
        const formatted = formatAppError(err, settingsStore.value.language);
        const msg = formatted.detail || ft.flexCardExportErrorToast;
        exportFeedback = { kind: "error", message: msg };
        toasts.push(msg, "error", 3600);
      }
    } finally {
      if (!destroyed) isExporting = false;
      if (shouldTerminateWorkerNow || destroyed || !effectiveOpen) {
        terminateActiveWorker();
      } else {
        scheduleIdleWorkerTermination();
      }
    }
  }

  // -------------------------------------------------------------------------
  // 3-Pass Dynamic Island Animation Loop
  // -------------------------------------------------------------------------

  function cancelAnimRaf() {
    if (animRafId !== null) {
      cancelAnimationFrame(animRafId);
      animRafId = null;
    }
  }

  function finishCloseIfNeeded() {
    if (closedNotified) return;
    closedNotified = true;
    abortCoverFetch();
    terminateActiveWorker("Flex Card closed");
    if (onClosed) onClosed();
    else onClose();
  }

  function tickIsland(now: number) {
    animRafId = null;
    if (destroyed) return;
    const dt = animLastTime > 0 ? Math.min(0.05, Math.max(0, (now - animLastTime) / 1000)) : 1 / 60;
    animLastTime = now;

    const target = effectiveOpen;
    const next = stepDynamicIsland(
      islandState,
      target,
      dt,
      anchorRect,
      cardTargetRect,
      { width: viewportWidth, height: viewportHeight }
    );
    islandState = next.state;
    islandFrame = next;
    onMorphProgress?.(next.progress);

    if (!next.state.settled) {
      animRafId = requestAnimationFrame(tickIsland);
    } else {
      animLastTime = 0;
      if (!target) finishCloseIfNeeded();
    }
  }

  function driveIslandTarget(target: boolean) {
    if (target) closedNotified = false;
    if (reducedMotion) {
      cancelAnimRaf();
      const settledFrame = createSettledDynamicIslandFrame(
        target,
        anchorRect,
        cardTargetRect,
        { width: viewportWidth, height: viewportHeight }
      );
      islandState = settledFrame.state;
      islandFrame = settledFrame;
      onMorphProgress?.(target ? 1 : 0);
      if (!target) finishCloseIfNeeded();
      return;
    }
    if (animRafId === null) {
      animLastTime = 0;
      animRafId = requestAnimationFrame(tickIsland);
    }
  }

  $effect(() => {
    const target = effectiveOpen;
    if (!animMounted) return;
    if (!target) {
      activeSheet = null;
      terminateActiveWorker("Flex Card closing");
    }
    driveIslandTarget(target);
  });

  function handleBackdropClick() {
    if (activeSheet !== null) {
      activeSheet = null;
      return;
    }
    handleRequestClose();
  }

  function handleRequestClose() {
    if (isExporting || !effectiveOpen) return;
    activeSheet = null;
    if (onClosed) onClose();
    else internalClosing = true;
  }

  onMount(() => {
    selectedTags = cleanTags.slice(0, 12);
    try {
      const savedAvatar = localStorage.getItem(AVATAR_STORAGE_KEY);
      if (savedAvatar && savedAvatar.startsWith("data:image/")) avatarDataUrl = savedAvatar;
      const savedName = localStorage.getItem(REVIEWER_NAME_STORAGE_KEY);
      if (savedName) reviewerName = sanitizeReviewerName(savedName);
      if (localStorage.getItem(SHOW_REVIEWER_NAME_STORAGE_KEY) === "1") showReviewerName = true;
    } catch {
      // Ignore storage read errors.
    }
    if (coverToken && coverPaletteCache.has(coverToken)) {
      surfacePalette = { ...coverPaletteCache.get(coverToken)! };
    }

    reducedMotion = prefersReducedMotion();
    animMounted = true;
    islandState = createDynamicIslandState(false);
    islandFrame = createSettledDynamicIslandFrame(
      false,
      anchorRect,
      cardTargetRect,
      { width: viewportWidth, height: viewportHeight }
    );
    driveIslandTarget(effectiveOpen);

    const onResize = () => {
      if (typeof window !== "undefined") {
        viewportWidth = window.innerWidth;
        viewportHeight = window.innerHeight;
      }
    };
    const unregisterBack = router.registerBackInterceptor(() => {
      if (activeSheet !== null) {
        activeSheet = null;
        return true;
      }
      if (effectiveOpen && !isExporting) {
        handleRequestClose();
        return true;
      }
      return false;
    });
    window.addEventListener("resize", onResize, { passive: true });
    return () => {
      unregisterBack();
      window.removeEventListener("resize", onResize);
    };
  });

  onDestroy(() => {
    destroyed = true;
    clearSaveSuccessTimer();
    abortCoverFetch();
    cancelAnimRaf();
    onMorphProgress?.(0);
    terminateActiveWorker("Flex Card unmounted");
    if (originalCoverBlobUrl) URL.revokeObjectURL(originalCoverBlobUrl);
  });
</script>

<div
  use:bodyPortal={{ zIndex: 65, lockScroll: false }}
  class="fixed inset-0 z-[65] isolate overflow-hidden"
  style="pointer-events: {effectiveOpen ? 'auto' : 'none'}; touch-action: none; overscroll-behavior: contain;"
  role="dialog"
  aria-modal="true"
  aria-label={ft.flexCardModalTitle}
  data-flex-modal-root
  data-anchor-x={anchorRect ? Math.round(anchorRect.left) : undefined}
  data-anchor-y={anchorRect ? Math.round(anchorRect.top) : undefined}
  data-anchor-w={anchorRect ? Math.round(anchorRect.width) : undefined}
  data-anchor-h={anchorRect ? Math.round(anchorRect.height) : undefined}
  data-anchor-radius={anchorRadius}
>
  <!-- Dimmed Backdrop (non-fullscreen floating overlay) -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    onclick={handleBackdropClick}
    onwheel={(e) => e.preventDefault()}
    data-flex-modal-backdrop
    class="fixed inset-0 bg-black/55"
    style="opacity: {islandFrame.backdropOpacity.toFixed(3)};"
  ></div>

  <!-- Pass 1: Solid Black Metaball SDF Silhouette (isolated from text/covers/backdrop-filter) -->
  <MetaballSilhouetteCanvas
    active={islandFrame.pass1.active}
    showProxyCard={islandFrame.pass1.showProxyCard}
    pillOpacity={islandFrame.pass1.pillOpacity}
    silhouetteOpacity={islandFrame.pass1.silhouetteOpacity}
    pillRect={islandFrame.pass1.pillRect}
    proxyCardRect={proxyCardSurfaceRect}
    sminKPx={islandFrame.pass1.sminKPx}
    squircleRadiusPx={proxyCardSurfaceRadiusPx}
    cardTiltZDeg={islandFrame.pass1.cardTiltZDeg}
    {viewportWidth}
    {viewportHeight}
  />

  <!-- Save Image Layer (strictly z-[15] behind z-[20] Flex Card so it slides out from behind on open & retracts behind first on close) -->
  <div
    data-flex-save-layer
    class="pointer-events-none fixed inset-0 z-[15]"
    style="visibility: {islandFrame.pass2.visible && islandFrame.pass3.saveSlideProgress > 0.005 ? 'visible' : 'hidden'};"
  >
    <div
      class="pointer-events-none absolute flex flex-col items-center"
      style="
        left: {cardTargetRect.left}px;
        top: {cardTargetRect.top + previewDims.height}px;
        width: {cardTargetRect.width}px;
        transform: translate3d(0px, {previewFit().liftY.toFixed(1)}px, 0) scale({previewFit().scale.toFixed(4)});
        transform-origin: 50% 0%;
        transition: {isMorphing || reducedMotion ? 'none' : 'transform 220ms cubic-bezier(0.22, 1, 0.36, 1)'};
      "
    >
      <div
        data-flex-save-tray
        class="mt-3 flex flex-col items-center gap-1.5"
        style="
          pointer-events: {islandFrame.pass3.saveSlideProgress > 0.7 && effectiveOpen ? 'auto' : 'none'};
          opacity: {islandFrame.pass3.saveBarOpacity.toFixed(3)};
          transform: translate3d(0px, {islandFrame.pass3.saveBarTranslateYPx.toFixed(2)}px, 0);
        "
      >
        <button
          type="button"
          use:pressable
          disabled={isExporting}
          onclick={() => void handleSaveImage()}
          data-flex-save-btn
          data-save-state={saveSuccess ? "saved" : "idle"}
          aria-label={ft.flexCardSaveImageBtn}
          class="inline-flex min-h-[42px] items-center justify-center gap-2 rounded-full border px-6 text-xs font-bold shadow-lg transition-colors disabled:opacity-55 {saveSuccess
            ? 'border-emerald-500 bg-emerald-500 text-white'
            : 'border-white/20 bg-black/80 text-white'}"
        >
          {#if isExporting}
            <LatticeLoader size="xs" tone="inherit" inline />
            <span>{ft.flexCardExportingStatic}</span>
          {:else if saveSuccess}
            <Check size={16} strokeWidth={2.75} />
            <span>{ft.flexCardSaveImageBtn}</span>
          {:else}
            <Download size={15} />
            <span>{ft.flexCardSaveImageBtn}</span>
          {/if}
        </button>

        {#if exportFeedback.kind === "success" || exportFeedback.kind === "error"}
          <p
            role={exportFeedback.kind === "error" ? "alert" : "status"}
            data-flex-export-feedback={exportFeedback.kind}
            class="m-0 rounded-full px-3 py-0.5 text-[11px] font-medium backdrop-blur-md"
            style="
              background-color: {exportFeedback.kind === 'error' ? 'rgba(127, 29, 29, 0.85)' : 'rgba(6, 78, 59, 0.85)'};
              color: #f8fafc;
            "
          >
            {exportFeedback.message}
          </p>
        {/if}
      </div>
    </div>
  </div>

  <!-- Pass 2: 3D Perspective Floating Card Stage -->
  <div
    data-flex-perspective-stage
    class="pointer-events-none fixed inset-0 z-[20]"
    style="
      perspective: {islandFrame.pass2.perspectivePx}px;
      perspective-origin: {islandFrame.pass2.perspectiveOriginCss};
    "
  >
    <div
      data-flex-floating-anchor
      class="pointer-events-none absolute flex flex-col items-center"
      style="
        left: {cardTargetRect.left}px;
        top: {cardTargetRect.top}px;
        width: {cardTargetRect.width}px;
        transform-style: preserve-3d;
        transform: translate3d(0px, {previewFit().liftY.toFixed(1)}px, 0) scale({previewFit().scale.toFixed(4)});
        transition: {isMorphing || reducedMotion ? 'none' : 'transform 220ms cubic-bezier(0.22, 1, 0.36, 1)'};
      "
    >
      <!-- Close Pill Top-Right (absolute so Pass 2 top matches cardTargetRect.top) -->
      <button
        type="button"
        use:pressable
        disabled={isExporting}
        onclick={handleRequestClose}
        aria-label={ft.flexCardClose}
        class="pointer-events-auto absolute -top-10 right-0 inline-flex h-8 w-8 items-center justify-center rounded-full border border-white/20 bg-black/70 text-white/90 disabled:opacity-45"
        style="
          pointer-events: {islandFrame.pass3.saveSlideProgress > 0.7 && effectiveOpen ? 'auto' : 'none'};
          opacity: {islandFrame.pass3.saveBarOpacity.toFixed(3)};
        "
      >
        <X size={15} />
      </button>

      <!-- Two-Sided 3D Flipping Shell (preserve-3d; opacity applied per-face so preserve-3d never flattens) -->
      <div
        data-flex-card-shell-3d
        class="relative"
        style="
          transform-style: preserve-3d;
          visibility: {islandFrame.pass2.visible ? 'visible' : 'hidden'};
          transform-origin: {islandFrame.pass2.transformOriginCss};
          transform: {islandFrame.pass2.transformCss || 'translate3d(0px, 0px, 0)'};
          will-change: transform;
        "
      >
        <!-- Front Face (0deg) -->
        <div
          data-flex-card-front
          class="relative"
          style="
            opacity: {islandFrame.pass2.opacity.toFixed(3)};
            backface-visibility: hidden;
            -webkit-backface-visibility: hidden;
            transform: rotateY(0deg);
          "
        >
          <!-- Pass 3: Isolated Interactive Flex Card Content -->
          <FlexCard
            resolved={resolvedPreviewState}
            width={previewDims.width}
            height={previewDims.height}
            coverUrl={activeCoverUrl}
            avatarUrl={avatarDataUrl}
            {coverLoading}
            coverError={coverError && Boolean(coverToken)}
            retryCoverLabel={ft.flexCardRetryCover}
            bind:coverImgEl={previewCoverImgEl}
            editingMode={isCardInteractive}
            showEditorChrome={!isExporting}
            {isMorphing}
            activeRegion={activeSheet === "color" ? "background" : activeSheet}
            addCommentHint={ft.flexCardAddCommentHint}
            addTagsHint={ft.flexCardAddTagsHint}
            swapCoverHint={ft.flexCardSwapCoverHint}
            pass3={isMorphing ? islandFrame.pass3 : null}
            onCoverLoad={() => {
              coverError = false;
            }}
            onCoverError={() => {
              if (!originalCoverBlobUrl) coverError = true;
            }}
            onRetryCover={() => {
              if (coverToken) void loadOriginalCover(coverToken);
            }}
            onTapBackground={() => {
              activeSheet = activeSheet === "color" ? null : "color";
            }}
            onTapComment={() => {
              activeSheet = activeSheet === "comment" ? null : "comment";
            }}
            onTapTags={() => {
              activeSheet = activeSheet === "tags" ? null : "tags";
            }}
            onCoverPanChange={(panX, panY) => {
              coverPanX = panX;
              coverPanY = panY;
            }}
            onCoverPlacementSwap={(next) => {
              coverPlacement = next;
            }}
          />

          <!-- Liquid Glass Bottom Specular Rim & Subtle Refractive Gloss (excluded from Canvas2D export) -->
          {#if !isExporting && islandFrame.pass2.glassReveal > 0.01}
            <div
              aria-hidden="true"
              data-flex-liquid-glass-rim
              class="pointer-events-none absolute z-[25]"
              style="
                left: {previewLayout.shadow.padLeft}px;
                top: {previewLayout.shadow.padTop}px;
                width: {previewLayout.cardRect.width}px;
                height: {previewLayout.cardRect.height}px;
                border-radius: {previewLayout.cardRect.radius}px;
                opacity: {islandFrame.pass2.glassReveal.toFixed(3)};
                border-bottom: 1.5px solid rgba(185, 210, 255, 0.48);
                box-shadow: inset 0 -3px 8px rgba(170, 200, 255, 0.28), inset 0 1px 0 rgba(255, 255, 255, 0.14);
                background: linear-gradient(180deg, transparent 74%, rgba(185, 210, 255, 0.08) 100%);
              "
            ></div>
          {/if}

          <!-- Atomic Handoff Solid Black Veil (opacity 1 -> 0 during glassReveal, inset to cardRect) -->
          {#if islandFrame.pass2.blackVeilOpacity > 0.002}
            <div
              aria-hidden="true"
              data-flex-atomic-veil
              class="pointer-events-none absolute z-30 bg-black"
              style="
                left: {previewLayout.shadow.padLeft}px;
                top: {previewLayout.shadow.padTop}px;
                width: {previewLayout.cardRect.width}px;
                height: {previewLayout.cardRect.height}px;
                border-radius: {previewLayout.cardRect.radius}px;
                opacity: {islandFrame.pass2.blackVeilOpacity.toFixed(3)};
              "
            ></div>
          {/if}
        </div>

        <!-- Back Face (180deg): Dark Obsidian Card Back + RtMaga Crest during extraction/flip -->
        <div
          aria-hidden="true"
          data-flex-card-back
          class="pointer-events-none absolute flex flex-col items-center justify-center overflow-hidden"
          style="
            left: {previewLayout.shadow.padLeft}px;
            top: {previewLayout.shadow.padTop}px;
            width: {previewLayout.cardRect.width}px;
            height: {previewLayout.cardRect.height}px;
            border-radius: {previewLayout.cardRect.radius}px;
            opacity: {islandFrame.pass2.opacity.toFixed(3)};
            backface-visibility: hidden;
            -webkit-backface-visibility: hidden;
            transform: rotateY(180deg);
            background: linear-gradient(155deg, #161926 0%, #090b12 58%, #05070b 100%);
            border: 1px solid rgba(185, 210, 255, 0.28);
            box-shadow: inset 0 -3px 10px rgba(170, 200, 255, 0.24), inset 0 1px 0 rgba(255, 255, 255, 0.16);
          "
        >
          <div class="flex flex-col items-center gap-2 opacity-85">
            <svg width="40" height="40" viewBox="0 0 100 100" fill="none">
              <rect x="3" y="3" width="94" height="94" rx="24" fill="#181a24" />
              <rect x="4.25" y="4.25" width="91.5" height="91.5" rx="22.75" stroke="rgba(255, 255, 255, 0.18)" stroke-width="2" />
              <path d="M21 31.8C21 28.4 24.7 26.4 27.6 28.2L50 41.8L72.4 28.2C75.3 26.4 79 28.4 79 31.8V61.2C79 61.9 78.5 62.5 77.8 62.7C69.1 64.9 60.4 68.7 52.8 73.7V53.6L50 51.9L47.2 53.6V73.7C39.6 68.7 30.9 64.9 22.2 62.7C21.5 62.5 21 61.9 21 61.2V31.8Z" fill="#f8fafc" />
              <path d="M49.5 52.7L75.6 37.6V41.5L53.4 54.4V73.7H49.5V52.7Z" fill="#0b0d14" />
              <path d="M53.4 54.4L75.6 41.5V60.2C68.1 62.5 60.6 66.2 53.4 70.9V54.4Z" fill={activeAccentHex} />
            </svg>
            <span class="text-xs font-bold tracking-wide text-white/80">RtMaga</span>
          </div>

          {#if islandFrame.pass2.blackVeilOpacity > 0.002}
            <div
              data-flex-atomic-veil-back
              class="pointer-events-none absolute inset-0 bg-black"
              style="opacity: {islandFrame.pass2.blackVeilOpacity.toFixed(3)};"
            ></div>
          {/if}
        </div>
      </div>
    </div>
  </div>

  <!-- Contextual iOS Frosted Bottom Sheet -->
  <FlexEditorBottomSheet
    {activeSheet}
    {infoBgMode}
    {infoBgColor}
    {aspectRatio}
    {shadowEnabled}
    {staticPreset}
    {personalNote}
    {reviewerName}
    {showReviewerName}
    {avatarDataUrl}
    availableTags={cleanTags}
    {selectedTags}
    {ft}
    onChangeInfoBgMode={(m) => {
      infoBgMode = m;
    }}
    onChangeInfoBgColor={(hex) => {
      infoBgColor = hex;
    }}
    onChangeAspectRatio={(r) => {
      aspectRatio = r;
    }}
    onChangeShadowEnabled={(next) => {
      shadowEnabled = next;
    }}
    onChangeStaticPreset={(p) => {
      staticPreset = p;
    }}
    onUpdatePersonalNote={updatePersonalNote}
    onUpdateReviewerName={updateReviewerName}
    onToggleShowReviewerName={setShowReviewerName}
    onPickAvatar={(file) => void handleAvatarPicked(file)}
    onClearAvatar={clearAvatar}
    onToggleTag={toggleTag}
    onDismiss={() => {
      activeSheet = null;
    }}
    onMetricsChange={(m) => {
      sheetMetrics = m;
    }}
  />
</div>
