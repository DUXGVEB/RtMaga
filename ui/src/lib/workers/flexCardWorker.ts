import {
  RADIANT_GIF_FRAME_COUNT,
  RADIANT_GIF_FRAME_DELAY_MS,
  allocateGifBinaryEnvelope,
  renderFlexCardToContext,
  type FlexCardRenderPayload,
} from "../flexCard";

export type FlexWorkerRequest =
  | {
      id: number;
      kind: "render-static";
      payload: FlexCardRenderPayload;
      /** Zero-copy transferred compressed cover bytes (decoded off-main-thread inside worker). */
      coverBytes: ArrayBuffer | null;
      coverMimeType?: string | null;
      /** Optional pre-decoded ImageBitmap fallback (closed strictly in finally). */
      coverBitmap?: ImageBitmap | null;
    }
  | {
      id: number;
      kind: "render-gif-frames";
      payload: FlexCardRenderPayload;
      /** Zero-copy transferred compressed cover bytes (decoded off-main-thread inside worker). */
      coverBytes: ArrayBuffer | null;
      coverMimeType?: string | null;
      /** Optional pre-decoded ImageBitmap fallback (closed strictly in finally). */
      coverBitmap?: ImageBitmap | null;
      frameCount?: number;
      delayMs?: number;
    };

export type FlexWorkerResponse =
  | {
      id: number;
      ok: true;
      kind: "render-static";
      pngBuffer: ArrayBuffer;
    }
  | {
      id: number;
      ok: true;
      kind: "render-gif-frames";
      packedGifEnvelope: ArrayBuffer;
      frameCount: number;
      delayMs: number;
    }
  | {
      id: number;
      ok: false;
      error: string;
    };

interface WorkerPostScope {
  postMessage(message: FlexWorkerResponse, transfer: Transferable[]): void;
}

function postWorkerMessage(msg: FlexWorkerResponse, transfer: Transferable[] = []): void {
  (self as unknown as WorkerPostScope).postMessage(msg, transfer);
}

function closeBitmapSafely(bitmap: ImageBitmap | null): void {
  if (!bitmap) return;
  try {
    bitmap.close();
  } catch {
    // Ignore already-closed ImageBitmap.
  }
}

function disposeOffscreenCanvas(canvas: OffscreenCanvas | null): void {
  if (!canvas) return;
  canvas.width = 0;
  canvas.height = 0;
}

self.addEventListener("message", (event: MessageEvent<FlexWorkerRequest>) => {
  const req = event.data;
  void handleRequest(req);
});

async function handleRequest(req: FlexWorkerRequest): Promise<void> {
  let bitmap: ImageBitmap | null = req.coverBitmap ?? null;
  let coverBytes: ArrayBuffer | null = req.coverBytes;
  let canvas: OffscreenCanvas | null = null;
  let ctx: OffscreenCanvasRenderingContext2D | null = null;

  // Release references stored on the request object immediately so GC can reclaim early.
  req.coverBytes = null;
  req.coverBitmap = null;

  try {
    if (typeof OffscreenCanvas === "undefined") {
      throw new Error("OffscreenCanvas is unavailable in this Web Worker environment");
    }

    if (!bitmap && coverBytes && coverBytes.byteLength > 0) {
      let coverBlob: Blob | null = new Blob(
        [coverBytes],
        req.coverMimeType ? { type: req.coverMimeType } : undefined
      );
      coverBytes = null;
      try {
        bitmap = await createImageBitmap(coverBlob);
      } finally {
        coverBlob = null;
      }
    } else {
      coverBytes = null;
    }

    const { width, height } = req.payload;
    canvas = new OffscreenCanvas(width, height);
    ctx = canvas.getContext("2d", { willReadFrequently: req.kind === "render-gif-frames" });
    if (!ctx) {
      throw new Error("Failed to acquire 2D OffscreenCanvas rendering context");
    }

    if (req.kind === "render-static") {
      renderFlexCardToContext(ctx, bitmap, req.payload, 0);

      // Staged peak-RAM disposal: close decoded cover bitmap BEFORE PNG compression.
      closeBitmapSafely(bitmap);
      bitmap = null;

      let pngBlob: Blob | null = await canvas.convertToBlob({ type: "image/png" });

      // Release 2K/4K OffscreenCanvas GPU/Skia backing surface BEFORE reading output ArrayBuffer.
      ctx = null;
      disposeOffscreenCanvas(canvas);
      canvas = null;

      const pngBuffer = await pngBlob.arrayBuffer();
      pngBlob = null;

      postWorkerMessage(
        {
          id: req.id,
          ok: true,
          kind: "render-static",
          pngBuffer,
        },
        [pngBuffer]
      );
      return;
    }

    // Radiant GIF: stream rendered frames directly into a single transferable binary envelope
    // (avoids allocating a duplicate 60+ MiB intermediate RGBA buffer).
    const frameCount = Math.max(1, Math.min(60, req.frameCount ?? RADIANT_GIF_FRAME_COUNT));
    const delayMs = Math.max(20, Math.min(500, req.delayMs ?? RADIANT_GIF_FRAME_DELAY_MS));
    let allocated: ReturnType<typeof allocateGifBinaryEnvelope> | null = allocateGifBinaryEnvelope(
      width,
      height,
      frameCount,
      delayMs
    );

    for (let i = 0; i < frameCount; i += 1) {
      const phase = (i / frameCount) * Math.PI * 2;
      renderFlexCardToContext(ctx, bitmap, req.payload, phase);
      const imgData = ctx.getImageData(0, 0, width, height);
      allocated.envelope.set(imgData.data, allocated.frameOffset + i * allocated.frameByteLen);
    }

    // Release decoded bitmap and OffscreenCanvas backing surface BEFORE posting envelope.
    closeBitmapSafely(bitmap);
    bitmap = null;
    ctx = null;
    disposeOffscreenCanvas(canvas);
    canvas = null;

    const transferable = allocated.buffer;
    allocated = null;

    postWorkerMessage(
      {
        id: req.id,
        ok: true,
        kind: "render-gif-frames",
        packedGifEnvelope: transferable,
        frameCount,
        delayMs,
      },
      [transferable]
    );
  } catch (err) {
    postWorkerMessage({
      id: req.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  } finally {
    // Strict memory disposal on both success and failure/cancellation paths.
    coverBytes = null;
    closeBitmapSafely(bitmap);
    bitmap = null;
    ctx = null;
    disposeOffscreenCanvas(canvas);
    canvas = null;
  }
}
