export interface NormalizedRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type BubbleRole = "dialogue" | "thought" | "narration" | "sfx";

export interface OverlayTypographyOptions {
  minFontPx?: number;
  maxFontPx?: number;
  paddingXPx?: number;
  paddingYPx?: number;
}

export interface OverlayTypographyResult {
  fontSizePx: number;
  lineHeight: number;
  lines: string[];
  fits: boolean;
}

const MIN_RECT_SIZE = 0.004;
const VIETNAMESE_DIACRITIC_RE =
  /[\u00C0-\u00FF\u0102\u0103\u0110\u0111\u0128\u0129\u0168\u0169\u01A0\u01A1\u01AF\u01B0\u1EA0-\u1EF9]/;
const CJK_WIDE_RE = /[\u3000-\u9FFF\uAC00-\uD7AF\uF900-\uFAFF\uFF00-\uFFEF]/;

export function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, value));
}

export function normalizeRect(
  rect?: Partial<NormalizedRect> | null,
  bbox?: [number, number, number, number] | null
): NormalizedRect {
  if (
    rect &&
    typeof rect.x === "number" &&
    typeof rect.y === "number" &&
    typeof rect.w === "number" &&
    typeof rect.h === "number" &&
    Number.isFinite(rect.w) &&
    Number.isFinite(rect.h) &&
    rect.w > 0 &&
    rect.h > 0
  ) {
    const x = clampUnit(rect.x);
    const y = clampUnit(rect.y);
    const w = Math.max(MIN_RECT_SIZE, Math.min(1 - x, rect.w));
    const h = Math.max(MIN_RECT_SIZE, Math.min(1 - y, rect.h));
    return { x, y, w, h };
  }

  if (bbox && bbox.length === 4) {
    const x1 = clampUnit(bbox[0] / 1000);
    const y1 = clampUnit(bbox[1] / 1000);
    const x2 = clampUnit(bbox[2] / 1000);
    const y2 = clampUnit(bbox[3] / 1000);
    const w = Math.max(MIN_RECT_SIZE, Math.min(1 - x1, x2 - x1));
    const h = Math.max(MIN_RECT_SIZE, Math.min(1 - y1, y2 - y1));
    return { x: x1, y: y1, w, h };
  }

  return { x: 0, y: 0, w: MIN_RECT_SIZE, h: MIN_RECT_SIZE };
}

export function rectToPercentStyle(rect: NormalizedRect): string {
  const x = (clampUnit(rect.x) * 100).toFixed(2);
  const y = (clampUnit(rect.y) * 100).toFixed(2);
  const w = (clampUnit(rect.w) * 100).toFixed(2);
  const h = (clampUnit(rect.h) * 100).toFixed(2);
  return `left: ${x}%; top: ${y}%; width: ${w}%; height: ${h}%;`;
}

export function hasVietnameseDiacritics(text: string): boolean {
  return VIETNAMESE_DIACRITIC_RE.test(text);
}

export function estimateTextWidthPx(text: string, fontSizePx: number): number {
  let width = 0;
  for (const ch of text) {
    if (ch === " ") {
      width += fontSizePx * 0.28;
    } else if (CJK_WIDE_RE.test(ch)) {
      width += fontSizePx * 0.96;
    } else if ("iljtI1!|.,:;'".includes(ch)) {
      width += fontSizePx * 0.34;
    } else if ("mwMW@#%&".includes(ch)) {
      width += fontSizePx * 0.78;
    } else {
      width += fontSizePx * 0.56;
    }
  }
  return width;
}

export function wrapTextToWidth(
  text: string,
  maxWidthPx: number,
  fontSizePx: number
): string[] {
  const trimmed = text.trim();
  if (!trimmed) return [];
  const safeWidth = Math.max(fontSizePx * 0.8, maxWidthPx);
  const paragraphs = trimmed.split(/\r?\n/);
  const lines: string[] = [];

  for (const para of paragraphs) {
    const words = para.trim().split(/\s+/).filter(Boolean);
    if (words.length === 0) continue;

    let currentLine = "";
    for (const word of words) {
      const candidate = currentLine ? `${currentLine} ${word}` : word;
      if (estimateTextWidthPx(candidate, fontSizePx) <= safeWidth) {
        currentLine = candidate;
        continue;
      }

      if (currentLine) {
        lines.push(currentLine);
        currentLine = "";
      }

      if (estimateTextWidthPx(word, fontSizePx) <= safeWidth) {
        currentLine = word;
      } else {
        let chunk = "";
        for (const ch of word) {
          const next = chunk + ch;
          if (chunk && estimateTextWidthPx(next, fontSizePx) > safeWidth) {
            lines.push(chunk);
            chunk = ch;
          } else {
            chunk = next;
          }
        }
        currentLine = chunk;
      }
    }

    if (currentLine) {
      lines.push(currentLine);
    }
  }

  return lines;
}

export function computeOverlayTypography(
  text: string,
  rect: NormalizedRect,
  overlayWidth: number,
  overlayHeight: number,
  options: OverlayTypographyOptions = {}
): OverlayTypographyResult {
  const minFontPx = options.minFontPx ?? 9;
  const maxFontPx = options.maxFontPx ?? 20;
  const paddingXPx = options.paddingXPx ?? 4;
  const paddingYPx = options.paddingYPx ?? 3;

  const trimmed = text.trim();
  const lineHeight = hasVietnameseDiacritics(trimmed) ? 1.24 : 1.16;

  if (!trimmed) {
    return { fontSizePx: minFontPx, lineHeight, lines: [], fits: true };
  }

  const boxW = Math.max(18, rect.w * Math.max(120, overlayWidth) - paddingXPx * 2);
  const boxH = Math.max(14, rect.h * Math.max(120, overlayHeight) - paddingYPx * 2);

  let bestFont = minFontPx;
  let bestLines = wrapTextToWidth(trimmed, boxW, minFontPx);
  let fits = false;

  for (let size = maxFontPx; size >= minFontPx; size -= 0.5) {
    const lines = wrapTextToWidth(trimmed, boxW, size);
    const totalHeight = lines.length * size * lineHeight;
    const maxLineW = lines.reduce(
      (max, line) => Math.max(max, estimateTextWidthPx(line, size)),
      0
    );

    if (totalHeight <= boxH && maxLineW <= boxW * 1.02) {
      bestFont = size;
      bestLines = lines;
      fits = true;
      break;
    }
  }

  return {
    fontSizePx: Number(bestFont.toFixed(1)),
    lineHeight,
    lines: bestLines,
    fits,
  };
}
