export type FlexCardMode = "light" | "dark";

export interface FlexCardData {
  title: string;
  author: string;
  source: string;
  status: string;
  genre: string;
  tags: string[];
  description: string;
  chapters: number | string;
  rating: number | string;
  views: number | string;
  url: string;
  progress: number;
  cover?: string;
}

export type FlexCardHotspot =
  | "cover"
  | "genre"
  | "meta"
  | "title"
  | "author"
  | "tags"
  | "desc"
  | "stats"
  | "foot"
  | "progress";

export type FlexCardInlineField =
  | "genre"
  | "source"
  | "status"
  | "title"
  | "author"
  | "tags"
  | "desc"
  | "chapters"
  | "rating"
  | "views"
  | "url";

export interface FlexCardVisibility {
  cover: boolean;
  genre: boolean;
  tags: boolean;
  desc: boolean;
  stats: boolean;
  qr: boolean;
  progress: boolean;
}

export interface FlexCardOffset {
  x: number;
  y: number;
}

export type FlexCardMovableSpot =
  | "genre"
  | "meta"
  | "title"
  | "author"
  | "tags"
  | "desc"
  | "stats"
  | "foot";

export interface FlexCardLayout {
  coverX: number;
  coverY: number;
  coverScale: number;
  coverSide: "left" | "right";
  offsets: Partial<Record<FlexCardMovableSpot, FlexCardOffset>>;
}

export function createDefaultFlexCardLayout(): FlexCardLayout {
  return {
    coverX: 50,
    coverY: 50,
    coverScale: 1,
    coverSide: "left",
    offsets: {},
  };
}

export function createDefaultFlexCardVisibility(): FlexCardVisibility {
  return {
    cover: true,
    genre: true,
    tags: true,
    desc: true,
    stats: true,
    qr: true,
    progress: true,
  };
}

export function normalizeFlexCardTags(tags: string[]): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const raw of tags) {
    for (const part of raw.split(/[,;、，；|]/)) {
      const clean = part.trim();
      if (!clean) continue;
      const low = clean.toLowerCase();
      if (seen.has(low)) continue;
      seen.add(low);
      out.push(clean);
    }
  }
  return out;
}

export function splitRatingForInlineEdit(raw: number | string): { prefix: string; value: string } {
  const text = String(raw ?? "").trim();
  if (!text) return { prefix: "★", value: "" };
  if (text.startsWith("★")) {
    const rest = text.slice(1).trim();
    if (rest === "—" || rest === "-" || rest === "--") {
      return { prefix: "★", value: "" };
    }
    return { prefix: "★", value: rest };
  }
  return { prefix: "★", value: text };
}

export function formatRatingFromInlineEdit(prefix: string, value: string): string {
  const cleanPrefix = prefix.trim() || "★";
  const cleanValue = value.trim();
  return cleanValue ? `${cleanPrefix} ${cleanValue}` : `${cleanPrefix} —`;
}
