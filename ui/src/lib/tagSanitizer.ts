const URL_OR_HANDLE_RE = /(?:https?:\/\/|www\.|\/\/|\bt\.me\/|\bbit\.ly\/|\btinyurl\.com\/|\bdiscord\.gg\/)/i;

const INTERNAL_SITE_PREFIX_RE = /^(?:generic|local|adapter):/i;

const DOMAIN_TLD_RE =
  /(?:^|[\s/([{-])(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+(?:com|net|org|vip|bet|club|win|top|xyz|io|vn|cc|tv|me|pro|site|live|online|app|link|click|gg|fun|icu|pw|ru|info|biz|co|us|uk|asia|store|shop|world|mobi|la|to|mx|sh|de|fr|jp|kr|cn|tw|hk|in|id|ph|th|moe|ac|so|cx|is|li|st|ws|dev|page|invalid)(?:$|[\s/)\]},:;!?])/i;

const SPAM_KEYWORDS = [
  "nha cai",
  "nhà cái",
  "ca cuoc",
  "cá cược",
  "casino",
  "xoc dia",
  "xóc đĩa",
  "tai xiu",
  "tài xỉu",
  "lo de",
  "lô đề",
  "no hu",
  "nổ hũ",
  "ban ca",
  "bắn cá",
  "khuyen mai",
  "khuyến mãi",
  "nap rut",
  "nạp rút",
  "keo nha cai",
  "kèo nhà cái",
  "soi keo",
  "soi kèo",
  "co bac",
  "cờ bạc",
  "da ga",
  "đá gà",
  "game bai",
  "game bài",
  "dang ky nhan",
  "đăng ký nhận",
  "telegram",
  "zalo",
  "hotline",
  "cskh",
];

const PHONE_SPAM_RE = /(?:\+?\d[\s.-]?){9,13}/;

function normalizeBrandToken(raw: string): string {
  return raw
    .toLowerCase()
    .replace(INTERNAL_SITE_PREFIX_RE, "")
    .replace(/^https?:\/\//, "")
    .replace(/^www\./, "")
    .replace(/[^a-z0-9]/g, "");
}

function matchesSiteHint(lowerTrimmed: string, siteHint?: string | null): boolean {
  if (!siteHint) return false;
  const cleanedSite = siteHint
    .trim()
    .toLowerCase()
    .replace(INTERNAL_SITE_PREFIX_RE, "")
    .replace(/^https?:\/\//, "")
    .replace(/^www\./, "")
    .split("/")[0];
  if (!cleanedSite) return false;
  if (lowerTrimmed === cleanedSite) return true;
  const hostRoot = cleanedSite.split(".")[0] ?? "";
  const compactTag = normalizeBrandToken(lowerTrimmed);
  const compactRoot = hostRoot.replace(/[^a-z0-9]/g, "");
  if (compactRoot.length >= 4 && compactTag === compactRoot) {
    return true;
  }
  return false;
}

export function sanitizeTagLabel(
  raw: string | null | undefined,
  siteHint?: string | null
): string | null {
  if (!raw) return null;
  const trimmed = raw.normalize("NFC").replace(/\s+/g, " ").trim();
  const charCount = [...trimmed].length;
  if (charCount === 0 || charCount > 48) return null;
  const hasCjk = /[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af]/.test(trimmed);
  if (!hasCjk && charCount < 2) return null;
  if (trimmed.startsWith("@") || trimmed.includes("://")) return null;
  if (INTERNAL_SITE_PREFIX_RE.test(trimmed)) return null;
  if (URL_OR_HANDLE_RE.test(trimmed)) return null;
  if (DOMAIN_TLD_RE.test(trimmed)) return null;
  if (PHONE_SPAM_RE.test(trimmed)) return null;
  const lower = trimmed.toLowerCase();
  if (matchesSiteHint(lower, siteHint)) return null;
  for (const kw of SPAM_KEYWORDS) {
    if (lower.includes(kw)) return null;
  }
  return trimmed;
}

export function sanitizeTagList(
  items: readonly string[] | null | undefined,
  siteHint?: string | null
): string[] {
  if (!items || items.length === 0) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of items) {
    const clean = sanitizeTagLabel(raw, siteHint);
    if (!clean) continue;
    const key = clean.toLowerCase();
    if (!seen.has(key)) {
      seen.add(key);
      out.push(clean);
    }
  }
  return out;
}
