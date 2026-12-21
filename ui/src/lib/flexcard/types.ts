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

export interface FlexCardVisibility {
  cover: boolean;
  genre: boolean;
  tags: boolean;
  desc: boolean;
  stats: boolean;
  qr: boolean;
  progress: boolean;
}
