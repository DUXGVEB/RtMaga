import {
  RADIANT_GIF_FRAME_COUNT,
  RADIANT_GIF_FRAME_DELAY_MS,
  packGifBinaryEnvelope,
  renderFlexCardToContext,
  type FlexCardRenderPayload,
} from "../flexCard";

export type FlexWorkerRequest =
  | {
      id: number;
      kind: "render-static";
      payload: FlexCardRenderPayload;
      coverBitmap: ImageBitmap | null;
    }
  | {
      id: number;
      kind: "render-gif-frames";
      payload: FlexCardRenderPayload;
      coverBitmap: ImageBitmap | null;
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

self.addEventListener("message", (event: MessageEvent<FlexWorkerRequest>) => {
  const req = event.data;
  void handleRequest(req);
});

async function handleRequest(req: FlexWorkerRequest): Promise<void> {
  const bitmap = req.coverBitmap;
  let canvas: OffscreenCanvas | null = null;
  try {
    if (typeof OffscreenCanvas === "undefined") {
      throw new Error("OffscreenCanvas is unavailable in this Web Worker environment");
    }

    const { width, height } = req.payload;
    canvas = new OffscreenCanvas(width, height);
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) {
      throw new Error("Failed to acquire 2D OffscreenCanvas rendering context");
    }

    if (req.kind === "render-static") {
      renderFlexCardToContext(ctx, bitmap, req.payload, 0);
      const blob = await canvas.convertToBlob({ type: "image/png" });
      const pngBuffer = await blob.arrayBuffer();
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

    // Radiant GIF: render seamless periodic loop frames on a single reusable OffscreenCanvas.
    const frameCount = Math.max(1, Math.min(60, req.frameCount ?? RADIANT_GIF_FRAME_COUNT));
    const delayMs = Math.max(20, Math.min(500, req.delayMs ?? RADIANT_GIF_FRAME_DELAY_MS));
    const frameByteLen = width * height * 4;
    const allFrames = new Uint8Array(frameByteLen * frameCount);

    for (let i = 0; i < frameCount; i += 1) {
      const phase = (i / frameCount) * Math.PI * 2;
      renderFlexCardToContext(ctx, bitmap, req.payload, phase);
      const imgData = ctx.getImageData(0, 0, width, height);
      allFrames.set(imgData.data, i * frameByteLen);
    }

    const envelope = packGifBinaryEnvelope(width, height, frameCount, delayMs, allFrames);
    const transferable = envelope.buffer;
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
    // Strict memory disposal: release transferred ImageBitmap & shrink OffscreenCanvas immediately.
    if (bitmap) {
      try {
        bitmap.close();
      } catch {
        // Ignore already-closed ImageBitmap.
      }
    }
    if (canvas) {
      canvas.width = 0;
      canvas.height = 0;
      canvas = null;
    }
  }
}
