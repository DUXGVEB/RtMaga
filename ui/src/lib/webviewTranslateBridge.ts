import type { PageRenderJson } from "./types";

export interface WebViewTranslateCaptureDetail {
  sessionId?: string;
  seq?: number;
  mangaId?: number;
  chapterUrl?: string;
  imagePath?: string;
}

export interface WebViewTranslateCancelDetail {
  sessionId?: string;
  seq?: number;
}

export interface WebViewTranslateBridgeDeps {
  translateSnapshot: (
    mangaId: number,
    chapterUrl: string,
    imagePath: string
  ) => Promise<PageRenderJson>;
  cancelTranslate: () => Promise<void>;
  updateOverlay: (
    sessionId: string,
    seq: number,
    renderJson: string | null,
    statusText: string,
    errorText: string | null
  ) => Promise<void>;
  formatError: (err: unknown) => string;
  statusNoText: () => string;
  statusDone: (count: number) => string;
  statusReady: () => string;
}

const MAX_TRACKED_SESSIONS = 4;

export class WebViewTranslateBridge {
  private readonly latestSeq = new Map<string, number>();
  private readonly deps: WebViewTranslateBridgeDeps;

  constructor(deps: WebViewTranslateBridgeDeps) {
    this.deps = deps;
  }

  private rememberSeq(sessionId: string, seq: number): boolean {
    const prev = this.latestSeq.get(sessionId) ?? 0;
    if (seq < prev) return false;
    this.latestSeq.set(sessionId, seq);
    if (this.latestSeq.size > MAX_TRACKED_SESSIONS) {
      const oldest = this.latestSeq.keys().next().value;
      if (oldest && oldest !== sessionId) {
        this.latestSeq.delete(oldest);
      }
    }
    return true;
  }

  private isCurrent(sessionId: string, seq: number): boolean {
    return this.latestSeq.get(sessionId) === seq;
  }

  handleCancel(detail: WebViewTranslateCancelDetail | null | undefined): void {
    const sessionId = detail?.sessionId?.trim();
    const seq = typeof detail?.seq === "number" ? detail.seq : 0;
    if (sessionId && seq > 0) {
      this.rememberSeq(sessionId, seq);
    }
    void this.deps.cancelTranslate().catch(() => {});
  }

  async handleCapture(detail: WebViewTranslateCaptureDetail | null | undefined): Promise<void> {
    const sessionId = detail?.sessionId?.trim();
    const seq = typeof detail?.seq === "number" ? detail.seq : 0;
    const mangaId = typeof detail?.mangaId === "number" ? detail.mangaId : 0;
    const chapterUrl = detail?.chapterUrl?.trim() ?? "";
    const imagePath = detail?.imagePath?.trim() ?? "";
    if (!sessionId || seq <= 0 || !imagePath) return;
    if (!this.rememberSeq(sessionId, seq)) return;

    try {
      const render = await this.deps.translateSnapshot(mangaId, chapterUrl, imagePath);
      if (!this.isCurrent(sessionId, seq)) return;
      if (!render.layers || render.layers.length === 0) {
        await this.deps.updateOverlay(sessionId, seq, null, this.deps.statusNoText(), null);
        return;
      }
      await this.deps.updateOverlay(
        sessionId,
        seq,
        JSON.stringify(render),
        this.deps.statusDone(render.layers.length),
        null
      );
    } catch (err) {
      if (!this.isCurrent(sessionId, seq)) return;
      const raw = String(err);
      if (raw.includes("CANCELLED")) return;
      if (raw.includes("SAME_SOURCE_TARGET")) {
        await this.deps
          .updateOverlay(sessionId, seq, null, this.deps.statusReady(), null)
          .catch(() => {});
        return;
      }
      const formatted = this.deps.formatError(err).trim();
      const compact = formatted.length > 72 ? `${formatted.slice(0, 69)}...` : formatted;
      await this.deps
        .updateOverlay(sessionId, seq, null, "", compact || "Translate failed")
        .catch(() => {});
    }
  }
}
