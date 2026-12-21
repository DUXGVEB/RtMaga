import { api } from "./api";

const qrCache = new Map<string, string>();

export async function getQrSvg(content: string): Promise<string> {
  const key = content.trim();
  if (!key) return "";
  const hit = qrCache.get(key);
  if (hit !== undefined) return hit;
  try {
    const svg = await api.renderQrSvg(key);
    qrCache.set(key, svg);
    return svg;
  } catch {
    return "";
  }
}
