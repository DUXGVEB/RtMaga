import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { MangaDownloadProgressEvent } from "../types";
import { libraryCache } from "./libraryCache.svelte";

class DownloadsStore {
  progressByManga = $state<Record<number, MangaDownloadProgressEvent>>({});
  private unlisten: UnlistenFn | null = null;

  async init(): Promise<void> {
    if (this.unlisten) return;
    this.unlisten = await listen<MangaDownloadProgressEvent>(
      "manga-download-progress",
      (event) => {
        const p = event.payload;
        this.progressByManga = {
          ...this.progressByManga,
          [p.mangaId]: p,
        };
        const detail = libraryCache.getMangaDetail(p.mangaId);
        if (detail) {
          detail.downloadStatus = p.status;
          if (
            p.currentChapterIndex != null &&
            p.currentChapterStatus != null &&
            detail.chapters[p.currentChapterIndex]
          ) {
            detail.chapters[p.currentChapterIndex].downloadStatus =
              p.currentChapterStatus;
            detail.chapters[p.currentChapterIndex].pageCount = p.imagesDone;
            detail.chapters[p.currentChapterIndex].downloadError = p.error;
          }
        }
      },
    );
  }

  get(mangaId: number): MangaDownloadProgressEvent | null {
    return this.progressByManga[mangaId] ?? null;
  }

  setSnapshot(p: MangaDownloadProgressEvent): void {
    this.progressByManga = {
      ...this.progressByManga,
      [p.mangaId]: p,
    };
  }
}

export const downloadsStore = new DownloadsStore();
