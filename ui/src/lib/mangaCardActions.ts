import { isMetadataOnlyChapterUrl, isTachibkCatalogSite } from "./comicFormats.ts";

export interface ResumableMangaItem {
  mangaId: number;
  site: string;
  chapterUrl: string | null | undefined;
  scrollRatio: number | null | undefined;
  pageIndex: number | null | undefined;
}

export type CoverResumeTarget =
  | {
      kind: "reader";
      mangaId: number;
      chapterUrl: string;
      scrollRatio: number;
      pageIndex: number;
    }
  | {
      kind: "detail";
      mangaId: number;
    };

export function resolveCoverResumeTarget(item: ResumableMangaItem): CoverResumeTarget {
  const chapterUrl = typeof item.chapterUrl === "string" ? item.chapterUrl.trim() : "";
  if (
    !chapterUrl ||
    isTachibkCatalogSite(item.site) ||
    isMetadataOnlyChapterUrl(chapterUrl)
  ) {
    return { kind: "detail", mangaId: item.mangaId };
  }
  const scrollRatio =
    typeof item.scrollRatio === "number" && Number.isFinite(item.scrollRatio)
      ? item.scrollRatio
      : 0;
  const pageIndex =
    typeof item.pageIndex === "number" && Number.isFinite(item.pageIndex)
      ? item.pageIndex
      : 0;
  return {
    kind: "reader",
    mangaId: item.mangaId,
    chapterUrl,
    scrollRatio,
    pageIndex,
  };
}
