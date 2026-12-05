import {
  renderFlexCardToContext,
  type FlexCardRenderPayload,
} from "../flexCard";

export interface FlexWorkerRequest {
  id: number;
  kind: "render-static";
  payload: FlexCardRenderPayload;
  /** Zero-copy transferred compressed cover bytes (decoded off-main-thread inside worker). */
  coverBytes: ArrayBuffer | null;
  coverMimeType?: string | null;
  /** Optional zero-copy transferred user avatar bytes for the Bottom Review Block. */
  avatarBytes?: ArrayBuffer | null;
  avatarMimeType?: string | null;
}

export type FlexWorkerResponse =
  | {
      id: number;
      ok: true;
      kind: "render-static";
      pngBuffer: ArrayBuffer;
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

async function decodeImageBytes(
  bytes: ArrayBuffer | null | undefined,
  mimeType?: string | null
): Promise<ImageBitmap | null> {
  if (!bytes || bytes.byteLength === 0) return null;
  let blob: Blob | null = new Blob([bytes], mimeType ? { type: mimeType } : undefined);
  try {
    return await createImageBitmap(blob);
  } finally {
    blob = null;
  }
}

self.addEventListener("message", (event: MessageEvent<FlexWorkerRequest>) => {
  void handleRequest(event.data);
});

async function handleRequest(req: FlexWorkerRequest): Promise<void> {
  let coverBitmap: ImageBitmap | null = null;
  let avatarBitmap: ImageBitmap | null = null;
  let coverBytes: ArrayBuffer | null = req.coverBytes;
  let avatarBytes: ArrayBuffer | null = req.avatarBytes ?? null;
  let canvas: OffscreenCanvas | null = null;
  let ctx: OffscreenCanvasRenderingContext2D | null = null;

  req.coverBytes = null;
  req.avatarBytes = null;

  try {
    if (typeof OffscreenCanvas === "undefined") {
      throw new Error("OffscreenCanvas is unavailable in this Web Worker environment");
    }

    coverBitmap = await decodeImageBytes(coverBytes, req.coverMimeType);
    coverBytes = null;

    if (avatarBytes && avatarBytes.byteLength > 0) {
      try {
        avatarBitmap = await decodeImageBytes(avatarBytes, req.avatarMimeType);
      } catch {
        avatarBitmap = null;
      }
      avatarBytes = null;
    }

    const { width, height } = req.payload;
    canvas = new OffscreenCanvas(width, height);
    ctx = canvas.getContext("2d");
    if (!ctx) {
      throw new Error("Failed to acquire 2D OffscreenCanvas rendering context");
    }

    renderFlexCardToContext(ctx, coverBitmap, req.payload, avatarBitmap);

    // Staged peak-RAM disposal: close decoded bitmaps BEFORE PNG compression.
    closeBitmapSafely(coverBitmap);
    coverBitmap = null;
    closeBitmapSafely(avatarBitmap);
    avatarBitmap = null;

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
  } catch (err) {
    postWorkerMessage({
      id: req.id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    });
  } finally {
    coverBytes = null;
    avatarBytes = null;
    closeBitmapSafely(coverBitmap);
    coverBitmap = null;
    closeBitmapSafely(avatarBitmap);
    avatarBitmap = null;
    ctx = null;
    disposeOffscreenCanvas(canvas);
    canvas = null;
  }
}
