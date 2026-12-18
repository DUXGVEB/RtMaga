import type { FlexCardData, FlexCardMode, FlexCardVisibility } from "./types";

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

function wrapLines(
  ctx: CanvasRenderingContext2D,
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
  visibility: Partial<FlexCardVisibility> = {}
): Promise<string> {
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

  const coverW = 38 * cqw;
  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, coverW, H);
  ctx.clip();
  ctx.fillStyle = cbg;
  ctx.fillRect(0, 0, coverW, H);
  if (coverImg) {
    const scale = Math.max(coverW / coverImg.width, H / coverImg.height);
    const dw = coverImg.width * scale;
    const dh = coverImg.height * scale;
    ctx.drawImage(coverImg, (coverW - dw) / 2, (H - dh) / 2, dw, dh);
  } else {
    const initials = (data.title.match(/\p{L}+/gu) ?? ["T"])
      .slice(0, 2)
      .map((w) => w[0].toUpperCase())
      .join("");
    ctx.fillStyle = iniCol;
    ctx.font = `800 ${18 * cqw}px system-ui, sans-serif`;
    ctx.textBaseline = "bottom";
    ctx.fillText(initials, 3.2 * cqw, H - 2.2 * cqw);
  }
  if (showGenre && data.genre) {
    ctx.font = `700 ${2.4 * cqw}px system-ui, sans-serif`;
    const tw = Math.min(24 * cqw, ctx.measureText(data.genre).width);
    const pw = tw + 5.2 * cqw;
    const ph = 4.8 * cqw;
    ctx.fillStyle = pillbg;
    drawRoundedRect(ctx, 3.2 * cqw, 3.2 * cqw, pw, ph, 999);
    ctx.fill();
    ctx.fillStyle = pillfg;
    ctx.textBaseline = "middle";
    ctx.fillText(data.genre, 5.8 * cqw, 3.2 * cqw + ph / 2, 24 * cqw);
  }
  ctx.restore();

  const panelX = coverW;
  const panelW = W - coverW;
  ctx.fillStyle = glass;
  ctx.fillRect(panelX, 0, panelW, H);

  const px = panelX + 4 * cqw;
  const maxTextW = panelW - 8 * cqw;
  let y = 3.6 * cqw;

  ctx.fillStyle = mute;
  ctx.font = `500 ${2.4 * cqw}px system-ui, sans-serif`;
  ctx.textBaseline = "top";
  ctx.fillText(data.source, px, y, maxTextW * 0.55);
  const statusW = ctx.measureText(data.status).width;
  ctx.fillText(data.status, panelX + panelW - 4 * cqw - Math.min(statusW, maxTextW * 0.4), y, maxTextW * 0.4);
  y += 4.2 * cqw;

  ctx.fillStyle = fg;
  ctx.font = `800 ${4.4 * cqw}px system-ui, sans-serif`;
  const titleLines = wrapLines(ctx, data.title, maxTextW, 3);
  for (const line of titleLines) {
    ctx.fillText(line, px, y);
    y += 5.2 * cqw;
  }
  y += 0.6 * cqw;

  ctx.fillStyle = mute;
  ctx.font = `400 ${2.6 * cqw}px system-ui, sans-serif`;
  ctx.fillText(`Tác giả ${data.author}`, px, y, maxTextW);
  y += 4.2 * cqw;

  if (showTags && data.tags.length > 0) {
    let tx = px;
    ctx.font = `500 ${2.3 * cqw}px system-ui, sans-serif`;
    for (const tag of data.tags.slice(0, 3)) {
      const tw = ctx.measureText(tag).width + 4 * cqw;
      if (tx + tw > px + maxTextW) break;
      ctx.fillStyle = chip;
      drawRoundedRect(ctx, tx, y, tw, 4.2 * cqw, 999);
      ctx.fill();
      ctx.fillStyle = fg;
      ctx.textBaseline = "middle";
      ctx.fillText(tag, tx + 2 * cqw, y + 2.1 * cqw);
      tx += tw + 1.1 * cqw;
    }
    ctx.textBaseline = "top";
  }

  let footY = H - 4.4 * cqw - 9 * cqw;
  if (showStats) {
    const statsY = footY - 11.5 * cqw;
    ctx.strokeStyle = sep;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(px, statsY);
    ctx.lineTo(px + maxTextW, statsY);
    ctx.stroke();

    const cols = [
      { v: String(data.chapters), l: "Chương" },
      { v: String(data.rating), l: "Đánh giá" },
      { v: String(data.views), l: "Lượt đọc" },
    ];
    const colW = maxTextW / 3;
    cols.forEach((c, idx) => {
      const cx = px + idx * colW + (idx > 0 ? 2.2 * cqw : 0);
      if (idx > 0) {
        ctx.beginPath();
        ctx.moveTo(px + idx * colW, statsY + 1.8 * cqw);
        ctx.lineTo(px + idx * colW, statsY + 9 * cqw);
        ctx.stroke();
      }
      ctx.fillStyle = fg;
      ctx.font = `700 ${4 * cqw}px system-ui, sans-serif`;
      ctx.fillText(c.v, cx, statsY + 1.8 * cqw, colW - 2.4 * cqw);
      ctx.fillStyle = mute;
      ctx.font = `400 ${2.2 * cqw}px system-ui, sans-serif`;
      ctx.fillText(c.l, cx, statsY + 6.6 * cqw, colW - 2.4 * cqw);
    });

    if (showDesc && data.description) {
      ctx.fillStyle = mute;
      ctx.font = `400 ${2.3 * cqw}px system-ui, sans-serif`;
      const descLines = wrapLines(ctx, data.description, maxTextW, 2);
      let dy = statsY - descLines.length * 3.2 * cqw - 2 * cqw;
      for (const line of descLines) {
        ctx.fillText(line, px, dy);
        dy += 3.2 * cqw;
      }
    }
  }

  let linkX = px;
  if (showQr && qrSvg) {
    const qrBox = 9 * cqw;
    ctx.fillStyle = "#ffffff";
    drawRoundedRect(ctx, px, footY, qrBox, qrBox, 1.4 * cqw);
    ctx.fill();
    const blob = new Blob([qrSvg], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const qrImg = await loadImage(url);
    URL.revokeObjectURL(url);
    if (qrImg) {
      ctx.drawImage(qrImg, px + 0.9 * cqw, footY + 0.9 * cqw, qrBox - 1.8 * cqw, qrBox - 1.8 * cqw);
    }
    linkX = px + qrBox + 2.2 * cqw;
  }

  const btnW = 17 * cqw;
  const btnH = 6.2 * cqw;
  const btnX = px + maxTextW - btnW;
  const btnY = footY + (9 * cqw - btnH) / 2;
  ctx.fillStyle = btnbg;
  drawRoundedRect(ctx, btnX, btnY, btnW, btnH, 999);
  ctx.fill();
  ctx.fillStyle = btnfg;
  ctx.font = `600 ${2.5 * cqw}px system-ui, sans-serif`;
  ctx.textBaseline = "middle";
  ctx.fillText("Đọc ngay →", btnX + 3 * cqw, btnY + btnH / 2);

  const linkW = Math.max(0, btnX - linkX - 2 * cqw);
  ctx.textBaseline = "top";
  ctx.fillStyle = fg;
  ctx.font = `600 ${2.5 * cqw}px system-ui, sans-serif`;
  ctx.fillText("Quét để đọc", linkX, footY + 1.8 * cqw, linkW);
  ctx.fillStyle = mute;
  ctx.font = `400 ${2.1 * cqw}px system-ui, sans-serif`;
  ctx.fillText(data.url.replace(/^https?:\/\//, ""), linkX, footY + 5 * cqw, linkW);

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
