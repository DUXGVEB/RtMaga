import {
  createDefaultFlexCardLayout,
  normalizeFlexCardTags,
  type FlexCardData,
  type FlexCardLayout,
  type FlexCardMode,
  type FlexCardMovableSpot,
  type FlexCardVisibility,
} from "./types";

export interface FlexCardPngLabels {
  authorLabel: string;
  chaptersLabel: string;
  ratingLabel: string;
  viewsLabel: string;
  scanToRead: string;
  readNow: string;
}

const DEFAULT_LABELS: FlexCardPngLabels = {
  authorLabel: "Author",
  chaptersLabel: "Chapters",
  ratingLabel: "Rating",
  viewsLabel: "Reads",
  scanToRead: "Scan to read",
  readNow: "Read now →",
};

function loadImage(src: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = src;
  });
}

function drawRoundedRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
) {
  ctx.beginPath();
  ctx.roundRect(x, y, w, h, r);
}

export function truncateWithEllipsis(
  ctx: Pick<CanvasRenderingContext2D, "measureText">,
  text: string,
  maxWidth: number
): string {
  const clean = text.trim();
  if (!clean || maxWidth <= 0) return "";
  if (ctx.measureText(clean).width <= maxWidth) return clean;
  const ellipsis = "…";
  if (ctx.measureText(ellipsis).width > maxWidth) return "";
  let lo = 0;
  let hi = clean.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (ctx.measureText(`${clean.slice(0, mid)}${ellipsis}`).width <= maxWidth) {
      lo = mid;
    } else {
      hi = mid - 1;
    }
  }
  const prefix = clean.slice(0, lo).trimEnd();
  return prefix ? `${prefix}${ellipsis}` : ellipsis;
}

export interface FlexCardFooterLines {
  showScanLabel: boolean;
  scanLabel: string | null;
  displayUrl: string;
}

export function resolveFlexCardFooterLines(
  showQr: boolean,
  hasQrSvg: boolean,
  scanToRead: string,
  rawUrl: string
): FlexCardFooterLines {
  const displayUrl = rawUrl.replace(/^https?:\/\//, "");
  const showScanLabel = showQr && hasQrSvg;
  return {
    showScanLabel,
    scanLabel: showScanLabel ? scanToRead : null,
    displayUrl,
  };
}

export function wrapLines(
  ctx: Pick<CanvasRenderingContext2D, "measureText">,
  text: string,
  maxWidth: number,
  maxLines: number
): string[] {
  const words = text.trim().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  const lines: string[] = [];
  let current = "";
  for (const word of words) {
    const test = current ? `${current} ${word}` : word;
    if (ctx.measureText(test).width <= maxWidth) {
      current = test;
    } else {
      if (current) lines.push(current);
      current = word;
      if (lines.length === maxLines) break;
    }
  }
  if (current && lines.length < maxLines) lines.push(current);
  if (lines.length === maxLines && words.join(" ").length > lines.join(" ").length) {
    let last = lines[maxLines - 1];
    while (last.length > 1 && ctx.measureText(`${last}…`).width > maxWidth) {
      last = last.slice(0, -1);
    }
    lines[maxLines - 1] = `${last}…`;
  }
  return lines;
}

export async function renderFlexCardPng(
  data: FlexCardData,
  mode: FlexCardMode,
  qrSvg: string,
  visibility: Partial<FlexCardVisibility> = {},
  layout: FlexCardLayout = createDefaultFlexCardLayout(),
  labels: FlexCardPngLabels = DEFAULT_LABELS
): Promise<string> {
  const offsetOf = (spot: FlexCardMovableSpot) => {
    const off = layout.offsets[spot];
    return { dx: (off?.x ?? 0) * cqw, dy: (off?.y ?? 0) * cqw };
  };
  const W = 1200;
  const H = 900;
  const cqw = W / 100;
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas 2D unavailable");

  const isLight = mode === "light";
  const fg = isLight ? "#111111" : "#ffffff";
  const mute = isLight ? "rgba(60, 60, 67, 0.62)" : "rgba(235, 235, 245, 0.62)";
  const glass = isLight ? "rgba(255, 255, 255, 0.72)" : "rgba(18, 18, 20, 0.68)";
  const sep = isLight ? "rgba(0, 0, 0, 0.12)" : "rgba(255, 255, 255, 0.16)";
  const chip = isLight ? "rgba(0, 0, 0, 0.07)" : "rgba(255, 255, 255, 0.12)";
  const btnbg = isLight ? "#111111" : "#ffffff";
  const btnfg = isLight ? "#ffffff" : "#111111";
  const cbg = isLight ? "#121214" : "#f1f1f3";
  const iniCol = isLight ? "#ffffff" : "#111111";
  const pillbg = isLight ? "#ffffff" : "#111111";
  const pillfg = isLight ? "#111111" : "#ffffff";
  const bgBase = isLight ? "#e4e4e8" : "#0c0c0e";

  const showCover = visibility.cover !== false;
  const showGenre = visibility.genre !== false;
  const showTags = visibility.tags !== false;
  const showDesc = visibility.desc !== false;
  const showStats = visibility.stats !== false;
  const showQr = visibility.qr !== false;
  const showProgress = visibility.progress !== false;

  const coverImg = showCover && data.cover ? await loadImage(data.cover) : null;

  ctx.save();
  drawRoundedRect(ctx, 0, 0, W, H, 50);
  ctx.clip();

  ctx.fillStyle = bgBase;
  ctx.fillRect(0, 0, W, H);
  if (coverImg) {
    ctx.save();
    ctx.filter = "blur(44px) saturate(1.2)";
    const scale = Math.max(W / coverImg.width, H / coverImg.height) * 1.1;
    const dw = coverImg.width * scale;
    const dh = coverImg.height * scale;
    ctx.drawImage(coverImg, (W - dw) / 2, (H - dh) / 2, dw, dh);
    ctx.restore();
  }

  const coverW = 48 * cqw;
  const coverOnRight = layout.coverSide === "right";
  const coverX0 = coverOnRight ? W - coverW : 0;
  ctx.save();
  ctx.beginPath();
  ctx.rect(coverX0, 0, coverW, H);
  ctx.clip();
  ctx.fillStyle = cbg;
  ctx.fillRect(coverX0, 0, coverW, H);
  if (coverImg) {
    const scale = Math.max(coverW / coverImg.width, H / coverImg.height) * Math.max(1, layout.coverScale);
    const dw = coverImg.width * scale;
    const dh = coverImg.height * scale;
    const fx = Math.max(0, Math.min(100, layout.coverX)) / 100;
    const fy = Math.max(0, Math.min(100, layout.coverY)) / 100;
    ctx.drawImage(coverImg, coverX0 + (coverW - dw) * fx, (H - dh) * fy, dw, dh);
  } else {
    const initials = (data.title.match(/\p{L}+/gu) ?? ["T"])
      .slice(0, 2)
      .map((w) => w[0].toUpperCase())
      .join("");
    ctx.fillStyle = iniCol;
    ctx.font = `800 ${18 * cqw}px system-ui, sans-serif`;
    ctx.textBaseline = "bottom";
    ctx.fillText(initials, coverX0 + 3.2 * cqw, H - 2.2 * cqw);
  }
  if (showGenre && data.genre) {
    const genreOff = offsetOf("genre");
    const rawGenre = data.genre.split(/[,;、，；|]/)[0]?.trim() || data.genre;
    ctx.font = `700 ${2.3 * cqw}px system-ui, sans-serif`;
    const cleanGenre = truncateWithEllipsis(ctx, rawGenre, 35 * cqw);
    const tw = ctx.measureText(cleanGenre).width;
    const pw = tw + 4.8 * cqw;
    const ph = 4.6 * cqw;
    const pillX = coverX0 + 3 * cqw + genreOff.dx;
    const pillY = 3 * cqw + genreOff.dy;
    ctx.fillStyle = pillbg;
    drawRoundedRect(ctx, pillX, pillY, pw, ph, 999);
    ctx.fill();
    ctx.fillStyle = pillfg;
    ctx.textBaseline = "middle";
    ctx.fillText(cleanGenre, pillX + 2.4 * cqw, pillY + ph / 2);
  }
  ctx.restore();

  const panelX = coverOnRight ? 0 : coverW;
  const panelW = W - coverW;
  ctx.fillStyle = glass;
  ctx.fillRect(panelX, 0, panelW, H);

  const px = panelX + 3 * cqw;
  const maxTextW = panelW - 6 * cqw;
  let y = 2.8 * cqw;

  const metaOff = offsetOf("meta");
  ctx.fillStyle = mute;
  ctx.font = `500 ${2.1 * cqw}px system-ui, sans-serif`;
  ctx.textBaseline = "top";
  const sourceText = truncateWithEllipsis(ctx, data.source, maxTextW * 0.55);
  const statusText = truncateWithEllipsis(ctx, data.status, maxTextW * 0.42);
  ctx.fillText(sourceText, px + metaOff.dx, y + metaOff.dy);
  const statusW = ctx.measureText(statusText).width;
  ctx.fillText(
    statusText,
    panelX + panelW - 3 * cqw - statusW + metaOff.dx,
    y + metaOff.dy
  );
  y += 3.5 * cqw;

  const titleOff = offsetOf("title");
  ctx.fillStyle = fg;
  ctx.font = `800 ${3.55 * cqw}px system-ui, sans-serif`;
  const titleLines = wrapLines(ctx, data.title, maxTextW, 2);
  for (const line of titleLines) {
    ctx.fillText(line, px + titleOff.dx, y + titleOff.dy);
    y += 4.2 * cqw;
  }
  y += 0.45 * cqw;

  const authorOff = offsetOf("author");
  const authorClean = data.author.trim();
  const authorPrefix = `${labels.authorLabel} `;
  ctx.fillStyle = mute;
  ctx.font = `400 ${2.2 * cqw}px system-ui, sans-serif`;
  ctx.fillText(authorPrefix, px + authorOff.dx, y + authorOff.dy);
  const authorPrefixW = ctx.measureText(authorPrefix).width;
  ctx.fillStyle = fg;
  ctx.font = `600 ${2.2 * cqw}px system-ui, sans-serif`;
  const authorVal = truncateWithEllipsis(
    ctx,
    authorClean || "—",
    Math.max(0, maxTextW - authorPrefixW)
  );
  ctx.fillText(authorVal, px + authorPrefixW + authorOff.dx, y + authorOff.dy);
  y += 3.5 * cqw;

  const splitTags = normalizeFlexCardTags(data.tags);
  if (showTags && splitTags.length > 0) {
    const tagsOff = offsetOf("tags");
    let tx = px;
    ctx.font = `500 ${1.9 * cqw}px system-ui, sans-serif`;
    const shown = splitTags.slice(0, 3);
    const moreCount = Math.max(0, splitTags.length - 3);
    const chips: Array<{ text: string; muted: boolean }> = shown.map((tag) => ({
      text: truncateWithEllipsis(ctx, tag, maxTextW * 0.45),
      muted: false,
    }));
    if (moreCount > 0) {
      chips.push({ text: `+${moreCount}`, muted: true });
    }
    for (const item of chips) {
      if (!item.text) continue;
      const tw = ctx.measureText(item.text).width + 2.9 * cqw;
      if (tx + tw > px + maxTextW) break;
      ctx.fillStyle = chip;
      drawRoundedRect(ctx, tx + tagsOff.dx, y + tagsOff.dy, tw, 3.5 * cqw, 999);
      ctx.fill();
      ctx.fillStyle = item.muted ? mute : fg;
      ctx.textBaseline = "middle";
      ctx.fillText(item.text, tx + 1.45 * cqw + tagsOff.dx, y + 1.75 * cqw + tagsOff.dy);
      tx += tw + 0.75 * cqw;
    }
    ctx.textBaseline = "top";
    y += 4.3 * cqw;
  }

  const qrBox = 11.4 * cqw;
  const footY = H - 3.3 * cqw - qrBox;
  const statsY = footY - 7.1 * cqw;
  if (showStats) {
    const statsOff = offsetOf("stats");
    ctx.strokeStyle = sep;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(px + statsOff.dx, statsY + statsOff.dy);
    ctx.lineTo(px + maxTextW + statsOff.dx, statsY + statsOff.dy);
    ctx.stroke();

    const cols = [
      { v: String(data.chapters), l: labels.chaptersLabel, w: maxTextW * (1 / 2.9), font: 2.65 },
      { v: String(data.rating), l: labels.ratingLabel, w: maxTextW * (0.9 / 2.9), font: 2.35 },
      { v: String(data.views), l: labels.viewsLabel, w: maxTextW * (1 / 2.9), font: 2.65 },
    ];
    let colOffset = px;
    cols.forEach((c, idx) => {
      const cx = colOffset + (idx > 0 ? 1.4 * cqw : 0);
      const colInnerW = Math.max(0, c.w - (idx > 0 ? 2 * cqw : 1 * cqw));
      if (idx > 0) {
        ctx.beginPath();
        ctx.moveTo(colOffset + statsOff.dx, statsY + 1.1 * cqw + statsOff.dy);
        ctx.lineTo(colOffset + statsOff.dx, statsY + 6 * cqw + statsOff.dy);
        ctx.stroke();
      }
      ctx.fillStyle = fg;
      ctx.font = `700 ${c.font * cqw}px system-ui, sans-serif`;
      ctx.fillText(truncateWithEllipsis(ctx, c.v, colInnerW), cx + statsOff.dx, statsY + 1.1 * cqw + statsOff.dy);
      ctx.fillStyle = mute;
      ctx.font = `400 ${1.75 * cqw}px system-ui, sans-serif`;
      ctx.fillText(truncateWithEllipsis(ctx, c.l, colInnerW), cx + statsOff.dx, statsY + 4.1 * cqw + statsOff.dy);
      colOffset += c.w;
    });
  }

  if (showDesc && data.description) {
    const descOff = offsetOf("desc");
    const descAnchorY = showStats ? statsY : footY;
    const descBottomY = descAnchorY - 1.2 * cqw;
    const descTopY = Math.min(descBottomY - 11 * cqw, y + 1.1 * cqw);
    const boxY = Math.max(y + 0.6 * cqw, descTopY);
    const boxH = Math.max(8 * cqw, descBottomY - boxY);
    const padX = 2 * cqw;
    const padY = 1.6 * cqw;
    const lineH = 3.6 * cqw;
    const maxCommentLines = Math.max(2, Math.min(5, Math.floor((boxH - padY * 2) / lineH)));

    ctx.fillStyle = chip;
    drawRoundedRect(ctx, px + descOff.dx, boxY + descOff.dy, maxTextW, boxH, 1.8 * cqw);
    ctx.fill();
    ctx.strokeStyle = sep;
    ctx.lineWidth = 1.5;
    drawRoundedRect(ctx, px + descOff.dx, boxY + descOff.dy, maxTextW, boxH, 1.8 * cqw);
    ctx.stroke();

    ctx.fillStyle = fg;
    ctx.font = `500 ${2.65 * cqw}px system-ui, sans-serif`;
    ctx.textBaseline = "top";
    const descLines = wrapLines(ctx, data.description, maxTextW - padX * 2, maxCommentLines);
    let dy = boxY + padY;
    for (const line of descLines) {
      ctx.fillText(line, px + padX + descOff.dx, dy + descOff.dy);
      dy += lineH;
    }
  }

  const footOff = offsetOf("foot");
  let linkX = px;
  if (showQr && qrSvg) {
    ctx.fillStyle = "#ffffff";
    drawRoundedRect(ctx, px + footOff.dx, footY + footOff.dy, qrBox, qrBox, 1.5 * cqw);
    ctx.fill();
    const blob = new Blob([qrSvg], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const qrImg = await loadImage(url);
    URL.revokeObjectURL(url);
    if (qrImg) {
      ctx.drawImage(
        qrImg,
        px + 0.85 * cqw + footOff.dx,
        footY + 0.85 * cqw + footOff.dy,
        qrBox - 1.7 * cqw,
        qrBox - 1.7 * cqw
      );
    }
    linkX = px + qrBox + 1.15 * cqw;
  }

  ctx.font = `600 ${1.95 * cqw}px system-ui, sans-serif`;
  const btnText = truncateWithEllipsis(ctx, labels.readNow, maxTextW * 0.4);
  const btnTextW = ctx.measureText(btnText).width;
  const btnW = Math.max(12 * cqw, btnTextW + 4.8 * cqw);
  const btnH = 4.6 * cqw;
  const btnX = px + maxTextW - btnW;
  const btnY = footY + (qrBox - btnH) / 2;
  ctx.fillStyle = btnbg;
  drawRoundedRect(ctx, btnX + footOff.dx, btnY + footOff.dy, btnW, btnH, 999);
  ctx.fill();
  ctx.fillStyle = btnfg;
  ctx.textBaseline = "middle";
  ctx.fillText(btnText, btnX + (btnW - btnTextW) / 2 + footOff.dx, btnY + btnH / 2 + footOff.dy);

  const linkW = Math.max(0, btnX - linkX - 1.15 * cqw);
  const footerLines = resolveFlexCardFooterLines(showQr, Boolean(qrSvg), labels.scanToRead, data.url);
  const truncatedUrl = truncateWithEllipsis(ctx, data.url.replace(/^https?:\/\//, ""), linkW);
  if (footerLines.showScanLabel && footerLines.scanLabel) {
    ctx.textBaseline = "top";
    ctx.fillStyle = fg;
    ctx.font = `600 ${2 * cqw}px system-ui, sans-serif`;
    ctx.fillText(
      truncateWithEllipsis(ctx, footerLines.scanLabel, linkW),
      linkX + footOff.dx,
      footY + qrBox * 0.5 - 2.2 * cqw + footOff.dy
    );
    ctx.fillStyle = mute;
    ctx.font = `400 ${1.75 * cqw}px system-ui, sans-serif`;
    ctx.fillText(
      truncatedUrl,
      linkX + footOff.dx,
      footY + qrBox * 0.5 + 0.4 * cqw + footOff.dy
    );
  } else {
    ctx.save();
    ctx.textBaseline = "middle";
    ctx.fillStyle = fg;
    ctx.globalAlpha = 0.78;
    ctx.font = `500 ${2 * cqw}px system-ui, sans-serif`;
    ctx.fillText(
      truncatedUrl,
      linkX + footOff.dx,
      footY + qrBox * 0.5 + footOff.dy
    );
    ctx.restore();
  }

  if (showProgress) {
    const progH = 0.9 * cqw;
    const pct = Math.min(100, Math.max(0, data.progress ?? 0)) / 100;
    ctx.fillStyle = sep;
    ctx.fillRect(panelX, H - progH, panelW, progH);
    ctx.fillStyle = fg;
    ctx.fillRect(panelX, H - progH, panelW * pct, progH);
  }

  ctx.restore();
  return canvas.toDataURL("image/png");
}
