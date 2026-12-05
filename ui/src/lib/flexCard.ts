import type { Language } from "./types";

export type FlexCardAspectRatio = "4:3" | "3:4" | "1:1" | "16:9" | "9:16" | "2:3" | "3:2";
export type FlexCardVariantGroup = "4:3" | "1:1" | "16:9" | "2:3";
export type FlexCardLayoutDirection = "row" | "column";
export type FlexCardStaticPreset = "720p" | "1080p" | "2K" | "4K";

export const FLEX_CARD_ASPECT_RATIOS: readonly FlexCardAspectRatio[] = [
  "4:3",
  "3:4",
  "1:1",
  "16:9",
  "9:16",
  "2:3",
  "3:2",
];

export const FLEX_STATIC_PRESETS: readonly FlexCardStaticPreset[] = [
  "720p",
  "1080p",
  "2K",
  "4K",
];

export const FLEX_COMMENT_MAX_CHARS = 220;

export interface FlexCardRatioConfig {
  aspectRatio: FlexCardAspectRatio;
  group: FlexCardVariantGroup;
  direction: FlexCardLayoutDirection;
  ratioW: number;
  ratioH: number;
  /** Fraction of card primary axis occupied by full-bleed cover layer (including soft feather). */
  coverBleedPct: number;
  /** Fraction of card primary axis where the info content zone begins. */
  infoStartPct: number;
  /** Four normalized scrim gradient stops (transparent -> soft -> dense -> solid surface). */
  scrimStops: readonly [number, number, number, number];
  maxVisibleTags: number;
  maxCommentLines: number;
  titleScale: number;
  progressFontScale: number;
  tagFontScale: number;
  commentFontScale: number;
  padScale: number;
  previewMaxWidth: number;
  previewMaxHeight: number;
}

/**
 * Unified configuration map for all 4 aspect-ratio variant groups (7 concrete ratios):
 * - 4:3 | 3:4 -> flex-row (Cover LEFT, info RIGHT)
 * - 1:1       -> flex-col (Cover TOP, info BOTTOM)
 * - 16:9 | 9:16 -> vertical stack (Cover TOP priority, info tiered sequentially BELOW)
 * - 2:3 | 3:2 -> flex-row (Cover LEFT, info RIGHT)
 */
export const FLEX_CARD_RATIO_CONFIGS: Readonly<Record<FlexCardAspectRatio, FlexCardRatioConfig>> =
  Object.freeze({
    "4:3": {
      aspectRatio: "4:3",
      group: "4:3",
      direction: "row",
      ratioW: 4,
      ratioH: 3,
      coverBleedPct: 0.62,
      infoStartPct: 0.50,
      scrimStops: [0.36, 0.45, 0.54, 0.62],
      maxVisibleTags: 3,
      maxCommentLines: 2,
      titleScale: 0.056,
      progressFontScale: 0.032,
      tagFontScale: 0.028,
      commentFontScale: 0.029,
      padScale: 0.044,
      previewMaxWidth: 400,
      previewMaxHeight: 300,
    },
    "3:4": {
      aspectRatio: "3:4",
      group: "4:3",
      direction: "row",
      ratioW: 3,
      ratioH: 4,
      coverBleedPct: 0.60,
      infoStartPct: 0.44,
      scrimStops: [0.28, 0.37, 0.46, 0.57],
      maxVisibleTags: 2,
      maxCommentLines: 3,
      titleScale: 0.049,
      progressFontScale: 0.030,
      tagFontScale: 0.026,
      commentFontScale: 0.028,
      padScale: 0.040,
      previewMaxWidth: 300,
      previewMaxHeight: 400,
    },
    "1:1": {
      aspectRatio: "1:1",
      group: "1:1",
      direction: "column",
      ratioW: 1,
      ratioH: 1,
      coverBleedPct: 0.64,
      infoStartPct: 0.50,
      scrimStops: [0.34, 0.44, 0.54, 0.63],
      maxVisibleTags: 3,
      maxCommentLines: 2,
      titleScale: 0.054,
      progressFontScale: 0.031,
      tagFontScale: 0.028,
      commentFontScale: 0.029,
      padScale: 0.044,
      previewMaxWidth: 340,
      previewMaxHeight: 340,
    },
    "16:9": {
      aspectRatio: "16:9",
      group: "16:9",
      direction: "column",
      ratioW: 16,
      ratioH: 9,
      coverBleedPct: 0.66,
      infoStartPct: 0.45,
      scrimStops: [0.24, 0.34, 0.46, 0.59],
      maxVisibleTags: 5,
      maxCommentLines: 2,
      titleScale: 0.052,
      progressFontScale: 0.030,
      tagFontScale: 0.027,
      commentFontScale: 0.028,
      padScale: 0.038,
      previewMaxWidth: 420,
      previewMaxHeight: 236,
    },
    "9:16": {
      aspectRatio: "9:16",
      group: "16:9",
      direction: "column",
      ratioW: 9,
      ratioH: 16,
      coverBleedPct: 0.64,
      infoStartPct: 0.54,
      scrimStops: [0.38, 0.47, 0.56, 0.63],
      maxVisibleTags: 4,
      maxCommentLines: 3,
      titleScale: 0.060,
      progressFontScale: 0.032,
      tagFontScale: 0.029,
      commentFontScale: 0.030,
      padScale: 0.046,
      previewMaxWidth: 248,
      previewMaxHeight: 440,
    },
    "2:3": {
      aspectRatio: "2:3",
      group: "2:3",
      direction: "row",
      ratioW: 2,
      ratioH: 3,
      coverBleedPct: 0.58,
      infoStartPct: 0.43,
      scrimStops: [0.28, 0.38, 0.48, 0.58],
      maxVisibleTags: 2,
      maxCommentLines: 3,
      titleScale: 0.047,
      progressFontScale: 0.029,
      tagFontScale: 0.025,
      commentFontScale: 0.027,
      padScale: 0.038,
      previewMaxWidth: 272,
      previewMaxHeight: 408,
    },
    "3:2": {
      aspectRatio: "3:2",
      group: "2:3",
      direction: "row",
      ratioW: 3,
      ratioH: 2,
      coverBleedPct: 0.63,
      infoStartPct: 0.51,
      scrimStops: [0.38, 0.47, 0.55, 0.63],
      maxVisibleTags: 3,
      maxCommentLines: 2,
      titleScale: 0.056,
      progressFontScale: 0.032,
      tagFontScale: 0.028,
      commentFontScale: 0.029,
      padScale: 0.044,
      previewMaxWidth: 408,
      previewMaxHeight: 272,
    },
  });

export interface FlexCardCoverTransform {
  zoom: number;
  /** Horizontal pan in `[-1, 1]`. */
  panX: number;
  /** Vertical pan in `[-1, 1]`. */
  panY: number;
}

export interface FlexCardSurfacePalette {
  /** Deep obsidian card surface hex (always dark, WCAG AAA contrast with white text). */
  surfaceHex: string;
  /** Comma-separated RGB triplet for `rgba(r, g, b, a)` scrim stops. */
  surfaceRgb: string;
  /** Subtle ambient glow RGB triplet derived from cover artwork for Shadow ON depth. */
  glowRgb: string;
  /** Progress bar gradient start color. */
  accentStart: string;
  /** Progress bar gradient end color. */
  accentEnd: string;
}

export const DEFAULT_FLEX_ACCENT = "#f43f5e";

export const DEFAULT_FLEX_SURFACE_PALETTE: Readonly<FlexCardSurfacePalette> = Object.freeze({
  surfaceHex: "#0f1119",
  surfaceRgb: "15, 17, 25",
  glowRgb: "148, 163, 184",
  accentStart: "#f43f5e",
  accentEnd: "#fb923c",
});

export interface FlexCardComposerState {
  title: string;
  aspectRatio: FlexCardAspectRatio;
  shadowEnabled: boolean;
  selectedTags: string[];
  totalChapters: number;
  chaptersRead: number;
  personalNote: string;
  coverTransform: FlexCardCoverTransform;
  surfacePalette?: FlexCardSurfacePalette;
  accentHex?: string;
}

export interface FlexCardResolvedRenderState {
  aspectRatio: FlexCardAspectRatio;
  group: FlexCardVariantGroup;
  direction: FlexCardLayoutDirection;
  shadowEnabled: boolean;
  title: string;
  selectedTags: string[];
  totalChapters: number;
  chaptersRead: number;
  readingPercent: number;
  personalNote: string;
  coverTransform: FlexCardCoverTransform;
  surfacePalette: FlexCardSurfacePalette;
}

export interface FlexCardRect {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}

export interface FlexCardShadowMetrics {
  enabled: boolean;
  padLeft: number;
  padRight: number;
  padTop: number;
  padBottom: number;
  keyOffsetY: number;
  keyBlur: number;
  keyColor: string;
  contactOffsetY: number;
  contactBlur: number;
  contactColor: string;
  glowBlur: number;
  glowAlpha: number;
}

export interface FlexCardLayoutMetrics {
  aspectRatio: FlexCardAspectRatio;
  group: FlexCardVariantGroup;
  direction: FlexCardLayoutDirection;
  outerWidth: number;
  outerHeight: number;
  cardRect: FlexCardRect;
  shadow: FlexCardShadowMetrics;
  shortEdge: number;
  padX: number;
  padY: number;
  /** Full-bleed cover rect relative to `cardRect` origin `(0, 0)`. */
  coverRect: FlexCardRect;
  /** Info panel rect relative to `cardRect` origin `(0, 0)`. */
  infoRect: FlexCardRect;
  /** Top-right pinned RtMaga logo pill metrics relative to `cardRect` origin. */
  brandInsetTop: number;
  brandInsetRight: number;
  brandIconSize: number;
  brandFontSize: number;
  brandPadX: number;
  brandPadY: number;
  brandGap: number;
  brandPillHeight: number;
  /** Top clearance inside `infoRect` so text never collides with top-right logo in row layouts. */
  infoContentTopPad: number;
  infoContentBottomPad: number;
  infoContentPadX: number;
  infoContentWidth: number;
  titleFontSize: number;
  titleLineHeight: number;
  titlePadBlock: number;
  progressIconSize: number;
  progressFontSize: number;
  progressBarHeight: number;
  progressRowGap: number;
  tagFontSize: number;
  tagHeight: number;
  tagPadX: number;
  tagGap: number;
  maxVisibleTags: number;
  commentFontSize: number;
  commentLineHeight: number;
  maxCommentLines: number;
  avatarSize: number;
  reviewPadX: number;
  reviewPadY: number;
  reviewGap: number;
  reviewRadius: number;
  sectionGap: number;
  scrimStops: readonly [number, number, number, number];
}

export interface FlexCardTagChipLayout {
  label: string;
  width: number;
  isOverflow: boolean;
}

export interface FlexCardTagRowLayout {
  chips: FlexCardTagChipLayout[];
  visibleTags: string[];
  overflowCount: number;
}

export interface FlexCardRenderPayload {
  resolved: FlexCardResolvedRenderState;
  width: number;
  height: number;
}

export interface FlexCardMediaSaveResult {
  saved: boolean;
  cancelled: boolean;
  fileName: string;
  savedPath: string | null;
  uri: string | null;
  bytes: number;
}

export interface FlexCardClipboardResult {
  copied: boolean;
  mimeType: string;
  mode: string;
  bytes: number;
}

export interface FlexCardShareResult {
  shared: boolean;
  mimeType: string;
  mode: string;
  bytes: number;
}

export interface FlexCardDictionary {
  flexCardShareBtn: string;
  flexCardModalTitle: string;
  flexCardClose: string;
  flexCardAspectRatioLabel: string;
  flexCardCoverSectionLabel: string;
  flexCardUseCustomCover: string;
  flexCardUploadCover: string;
  flexCardResetCover: string;
  flexCardCoverZoom: string;
  flexCardCoverPanX: string;
  flexCardCoverPanY: string;
  flexCardFieldsSectionLabel: string;
  flexCardTagsLabel: string;
  flexCardDropShadowToggle: string;
  flexCardPersonalNoteLabel: string;
  flexCardPersonalNotePlaceholder: string;
  flexCardAvatarLabel: string;
  flexCardAvatarUploadBtn: string;
  flexCardAvatarClearBtn: string;
  flexCardResolutionLabel: string;
  flexCardSaveBtn: string;
  flexCardCopyBtn: string;
  flexCardRetryCover: string;
  flexCardExportingStatic: string;
  flexCardSavedToast: (name: string) => string;
  flexCardCopiedToast: string;
  flexCardSharedToast: string;
  flexCardExportErrorToast: string;
}

const FLEX_DICT_EN: FlexCardDictionary = {
  flexCardShareBtn: "Share",
  flexCardModalTitle: "Share Card",
  flexCardClose: "Close",
  flexCardAspectRatioLabel: "Aspect Ratio",
  flexCardCoverSectionLabel: "Cover Framing",
  flexCardUseCustomCover: "Custom Cover",
  flexCardUploadCover: "Choose Image",
  flexCardResetCover: "Reset",
  flexCardCoverZoom: "Zoom",
  flexCardCoverPanX: "Horizontal Pan",
  flexCardCoverPanY: "Vertical Pan",
  flexCardFieldsSectionLabel: "Card Details",
  flexCardTagsLabel: "Tags",
  flexCardDropShadowToggle: "Shadow",
  flexCardPersonalNoteLabel: "Personal Review",
  flexCardPersonalNotePlaceholder: "Add a short impression or recommendation…",
  flexCardAvatarLabel: "Reviewer Photo",
  flexCardAvatarUploadBtn: "Choose Photo",
  flexCardAvatarClearBtn: "Remove",
  flexCardResolutionLabel: "Quality",
  flexCardSaveBtn: "Save",
  flexCardCopyBtn: "Copy to Clipboard",
  flexCardRetryCover: "Retry Cover",
  flexCardExportingStatic: "Creating image…",
  flexCardSavedToast: (name) => `Saved ${name}`,
  flexCardCopiedToast: "Copied share card to clipboard",
  flexCardSharedToast: "Share sheet opened",
  flexCardExportErrorToast: "Failed to export share card",
};

const FLEX_DICT_VI: FlexCardDictionary = {
  flexCardShareBtn: "Chia sẻ",
  flexCardModalTitle: "Thẻ chia sẻ",
  flexCardClose: "Đóng",
  flexCardAspectRatioLabel: "Tỷ lệ khung hình",
  flexCardCoverSectionLabel: "Khung ảnh bìa",
  flexCardUseCustomCover: "Ảnh bìa tùy chỉnh",
  flexCardUploadCover: "Chọn ảnh",
  flexCardResetCover: "Đặt lại",
  flexCardCoverZoom: "Thu phóng",
  flexCardCoverPanX: "Dịch ngang",
  flexCardCoverPanY: "Dịch dọc",
  flexCardFieldsSectionLabel: "Thông tin thẻ",
  flexCardTagsLabel: "Thẻ",
  flexCardDropShadowToggle: "Đổ bóng",
  flexCardPersonalNoteLabel: "Nhận xét cá nhân",
  flexCardPersonalNotePlaceholder: "Viết cảm nhận ngắn hoặc lời giới thiệu…",
  flexCardAvatarLabel: "Ảnh đại diện",
  flexCardAvatarUploadBtn: "Chọn ảnh",
  flexCardAvatarClearBtn: "Xóa ảnh",
  flexCardResolutionLabel: "Độ phân giải",
  flexCardSaveBtn: "Lưu",
  flexCardCopyBtn: "Sao chép vào bộ nhớ tạm",
  flexCardRetryCover: "Tải lại ảnh bìa",
  flexCardExportingStatic: "Đang tạo ảnh…",
  flexCardSavedToast: (name) => `Đã lưu ${name}`,
  flexCardCopiedToast: "Đã sao chép thẻ chia sẻ vào bộ nhớ tạm",
  flexCardSharedToast: "Đã mở chia sẻ thẻ",
  flexCardExportErrorToast: "Không thể xuất thẻ chia sẻ",
};

const FLEX_DICT_ZH: FlexCardDictionary = {
  flexCardShareBtn: "分享",
  flexCardModalTitle: "漫画分享卡片",
  flexCardClose: "关闭",
  flexCardAspectRatioLabel: "画面比例",
  flexCardCoverSectionLabel: "封面构图",
  flexCardUseCustomCover: "自定义封面",
  flexCardUploadCover: "选择图片",
  flexCardResetCover: "重置",
  flexCardCoverZoom: "缩放",
  flexCardCoverPanX: "水平偏移",
  flexCardCoverPanY: "垂直偏移",
  flexCardFieldsSectionLabel: "卡片信息",
  flexCardTagsLabel: "标签",
  flexCardDropShadowToggle: "卡片阴影",
  flexCardPersonalNoteLabel: "个人短评",
  flexCardPersonalNotePlaceholder: "写一句简短评价或推荐语…",
  flexCardAvatarLabel: "评论头像",
  flexCardAvatarUploadBtn: "选择头像",
  flexCardAvatarClearBtn: "移除",
  flexCardResolutionLabel: "清晰度",
  flexCardSaveBtn: "保存",
  flexCardCopyBtn: "复制",
  flexCardRetryCover: "重试封面",
  flexCardExportingStatic: "正在渲染图片…",
  flexCardSavedToast: (name) => `已保存 ${name}`,
  flexCardCopiedToast: "已复制到剪贴板",
  flexCardSharedToast: "已分享卡片",
  flexCardExportErrorToast: "导出分享卡片失败",
};

const FLEX_DICT_JA: FlexCardDictionary = {
  flexCardShareBtn: "共有",
  flexCardModalTitle: "共有カード",
  flexCardClose: "閉じる",
  flexCardAspectRatioLabel: "比率",
  flexCardCoverSectionLabel: "表紙トリミング",
  flexCardUseCustomCover: "カスタム表紙",
  flexCardUploadCover: "画像を選択",
  flexCardResetCover: "リセット",
  flexCardCoverZoom: "ズーム",
  flexCardCoverPanX: "横位置",
  flexCardCoverPanY: "縦位置",
  flexCardFieldsSectionLabel: "表示項目",
  flexCardTagsLabel: "タグ",
  flexCardDropShadowToggle: "シャドウ",
  flexCardPersonalNoteLabel: "ひとこと感想",
  flexCardPersonalNotePlaceholder: "短い感想やおすすめコメントを入力…",
  flexCardAvatarLabel: "アイコン画像",
  flexCardAvatarUploadBtn: "画像を選択",
  flexCardAvatarClearBtn: "削除",
  flexCardResolutionLabel: "解像度",
  flexCardSaveBtn: "保存",
  flexCardCopyBtn: "コピー",
  flexCardRetryCover: "表紙を再読込",
  flexCardExportingStatic: "画像を生成中…",
  flexCardSavedToast: (name) => `${name} を保存しました`,
  flexCardCopiedToast: "クリップボードにコピーしました",
  flexCardSharedToast: "共有メニューを開きました",
  flexCardExportErrorToast: "カードの書き出しに失敗しました",
};

const FLEX_DICT_RU: FlexCardDictionary = {
  flexCardShareBtn: "Поделиться",
  flexCardModalTitle: "Карточка манги",
  flexCardClose: "Закрыть",
  flexCardAspectRatioLabel: "Формат",
  flexCardCoverSectionLabel: "Обложка",
  flexCardUseCustomCover: "Своя обложка",
  flexCardUploadCover: "Выбрать файл",
  flexCardResetCover: "Сброс",
  flexCardCoverZoom: "Масштаб",
  flexCardCoverPanX: "Сдвиг X",
  flexCardCoverPanY: "Сдвиг Y",
  flexCardFieldsSectionLabel: "Элементы карточки",
  flexCardTagsLabel: "Теги",
  flexCardDropShadowToggle: "Тень карточки",
  flexCardPersonalNoteLabel: "Личная заметка",
  flexCardPersonalNotePlaceholder: "Короткий отзыв или рекомендация…",
  flexCardAvatarLabel: "Аватар",
  flexCardAvatarUploadBtn: "Выбрать фото",
  flexCardAvatarClearBtn: "Удалить",
  flexCardResolutionLabel: "Качество",
  flexCardSaveBtn: "Сохранить",
  flexCardCopyBtn: "Копировать",
  flexCardRetryCover: "Повторить",
  flexCardExportingStatic: "Рендеринг PNG…",
  flexCardSavedToast: (name) => `Сохранено: ${name}`,
  flexCardCopiedToast: "Карточка скопирована в буфер обмена",
  flexCardSharedToast: "Карточка отправлена",
  flexCardExportErrorToast: "Не удалось экспортировать карточку",
};

const FLEX_DICT_KO: FlexCardDictionary = {
  flexCardShareBtn: "공유",
  flexCardModalTitle: "공유 카드",
  flexCardClose: "닫기",
  flexCardAspectRatioLabel: "화면 비율",
  flexCardCoverSectionLabel: "표지 프레이밍",
  flexCardUseCustomCover: "사용자 지정 표지",
  flexCardUploadCover: "이미지 선택",
  flexCardResetCover: "초기화",
  flexCardCoverZoom: "확대",
  flexCardCoverPanX: "가로 이동",
  flexCardCoverPanY: "세로 이동",
  flexCardFieldsSectionLabel: "카드 항목",
  flexCardTagsLabel: "태그",
  flexCardDropShadowToggle: "카드 그림자",
  flexCardPersonalNoteLabel: "개인 메모",
  flexCardPersonalNotePlaceholder: "짧은 감상이나 추천 문구를 입력하세요…",
  flexCardAvatarLabel: "프로필 사진",
  flexCardAvatarUploadBtn: "사진 선택",
  flexCardAvatarClearBtn: "삭제",
  flexCardResolutionLabel: "해상도",
  flexCardSaveBtn: "저장",
  flexCardCopyBtn: "복사",
  flexCardRetryCover: "표지 다시 불러오기",
  flexCardExportingStatic: "이미지 렌더링 중…",
  flexCardSavedToast: (name) => `${name} 저장됨`,
  flexCardCopiedToast: "카드를 클립보드에 복사했습니다",
  flexCardSharedToast: "공유 시트를 열었습니다",
  flexCardExportErrorToast: "카드 내보내기에 실패했습니다",
};

const FLEX_DICT_TH: FlexCardDictionary = {
  flexCardShareBtn: "แชร์",
  flexCardModalTitle: "การ์ดแชร์มังงะ",
  flexCardClose: "ปิด",
  flexCardAspectRatioLabel: "อัตราส่วน",
  flexCardCoverSectionLabel: "จัดกรอบปก",
  flexCardUseCustomCover: "ใช้ปกที่กำหนดเอง",
  flexCardUploadCover: "เลือกรูปภาพ",
  flexCardResetCover: "รีเซ็ต",
  flexCardCoverZoom: "ซูม",
  flexCardCoverPanX: "เลื่อนแนวนอน",
  flexCardCoverPanY: "เลื่อนแนวตั้ง",
  flexCardFieldsSectionLabel: "รายละเอียดการ์ด",
  flexCardTagsLabel: "แท็ก",
  flexCardDropShadowToggle: "เงาการ์ด",
  flexCardPersonalNoteLabel: "โน้ตส่วนตัว",
  flexCardPersonalNotePlaceholder: "เขียนความประทับใจสั้นๆ หรือคำแนะนำ…",
  flexCardAvatarLabel: "รูปโปรไฟล์",
  flexCardAvatarUploadBtn: "เลือกรูป",
  flexCardAvatarClearBtn: "ลบ",
  flexCardResolutionLabel: "ความละเอียด",
  flexCardSaveBtn: "บันทึก",
  flexCardCopyBtn: "คัดลอก",
  flexCardRetryCover: "โหลดปกใหม่",
  flexCardExportingStatic: "กำลังเรนเดอร์ภาพ…",
  flexCardSavedToast: (name) => `บันทึก ${name} แล้ว`,
  flexCardCopiedToast: "คัดลอกการ์ดไปยังคลิปบอร์ดแล้ว",
  flexCardSharedToast: "แชร์การ์ดแล้ว",
  flexCardExportErrorToast: "ส่งออกการ์ดไม่สำเร็จ",
};

export const FLEX_CARD_DICTIONARIES: Record<Language, FlexCardDictionary> = {
  en: FLEX_DICT_EN,
  vi: FLEX_DICT_VI,
  zh: FLEX_DICT_ZH,
  ja: FLEX_DICT_JA,
  ru: FLEX_DICT_RU,
  ko: FLEX_DICT_KO,
  th: FLEX_DICT_TH,
};

/**
 * Reads Flex Card i18n keys from `settingsStore.t` when wired in `i18n.ts`, falling back to
 * the matching 7-locale Flex Card dictionary seamlessly.
 */
export function resolveFlexCardStrings(
  dict: Partial<FlexCardDictionary> | null | undefined,
  lang: Language
): FlexCardDictionary {
  const base = FLEX_CARD_DICTIONARIES[lang] ?? FLEX_DICT_EN;
  if (!dict) return base;
  const out: FlexCardDictionary = { ...base };
  for (const key of Object.keys(base) as (keyof FlexCardDictionary)[]) {
    const val = dict[key];
    if (val !== undefined) {
      (out as unknown as Record<string, unknown>)[key] = val;
    }
  }
  return out;
}

export function clampNumber(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, value));
}

function normalizeAccentHex(raw?: string | null): string {
  const cleaned = (raw ?? "").trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{3}$/.test(cleaned)) {
    return `#${cleaned
      .split("")
      .map((ch) => ch + ch)
      .join("")
      .toLowerCase()}`;
  }
  if (/^[0-9a-fA-F]{6}$/.test(cleaned)) {
    return `#${cleaned.toLowerCase()}`;
  }
  return DEFAULT_FLEX_ACCENT;
}

function parseHexChannels(hex: string): [number, number, number] {
  const norm = normalizeAccentHex(hex);
  return [
    Number.parseInt(norm.slice(1, 3), 16),
    Number.parseInt(norm.slice(3, 5), 16),
    Number.parseInt(norm.slice(5, 7), 16),
  ];
}

function channelsToHex(r: number, g: number, b: number): string {
  const toByte = (v: number) =>
    Math.round(clampNumber(v, 0, 255))
      .toString(16)
      .padStart(2, "0");
  return `#${toByte(r)}${toByte(g)}${toByte(b)}`;
}

/**
 * Derives a cohesive progress-bar accent gradient (`accentStart -> accentEnd`) from the active
 * app accent color without exposing any card background color controls.
 */
export function buildAccentGradient(accentHex?: string | null): {
  accentStart: string;
  accentEnd: string;
} {
  const accentStart = normalizeAccentHex(accentHex);
  const [r, g, b] = parseHexChannels(accentStart);
  // Subtle luminous warm lift at the trailing edge of the pill fill.
  const accentEnd = channelsToHex(
    r + (255 - r) * 0.36,
    g + (255 - g) * 0.44,
    b + (255 - b) * 0.16
  );
  return { accentStart, accentEnd };
}

/**
 * Extracts a single cohesive dark obsidian card surface & subtle ambient glow RGB from cover
 * RGBA pixels. Surface luminance is strictly capped dark so light typography keeps >13:1 contrast.
 */
export function extractDarkSurfacePaletteFromRgba(
  rgba: Uint8ClampedArray | Uint8Array | null | undefined,
  width: number,
  height: number,
  accentHex?: string | null
): FlexCardSurfacePalette {
  const { accentStart, accentEnd } = buildAccentGradient(accentHex);
  const totalPixels = rgba ? Math.floor(Math.min(width * height, rgba.length / 4)) : 0;
  if (!rgba || totalPixels <= 0) {
    return {
      ...DEFAULT_FLEX_SURFACE_PALETTE,
      accentStart,
      accentEnd,
    };
  }

  const stride = Math.max(1, Math.floor(totalPixels / 256));
  let sumR = 0;
  let sumG = 0;
  let sumB = 0;
  let totalWeight = 0;

  for (let i = 0; i < totalPixels; i += stride) {
    const off = i * 4;
    const a = rgba[off + 3] ?? 255;
    if (a < 128) continue;
    const r = rgba[off] ?? 0;
    const g = rgba[off + 1] ?? 0;
    const b = rgba[off + 2] ?? 0;
    const maxC = Math.max(r, g, b);
    const minC = Math.min(r, g, b);
    const chroma = (maxC - minC) / 255;
    const lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
    // Favor chromatic midtones so pure white/black page margins don't dominate the subtle tint.
    const midWeight = 1 - Math.abs(lum - 0.5) * 1.1;
    const weight = 0.25 + chroma * 1.6 + Math.max(0, midWeight) * 0.45;
    sumR += r * weight;
    sumG += g * weight;
    sumB += b * weight;
    totalWeight += weight;
  }

  if (totalWeight <= 0) {
    return {
      ...DEFAULT_FLEX_SURFACE_PALETTE,
      accentStart,
      accentEnd,
    };
  }

  const domR = sumR / totalWeight;
  const domG = sumG / totalWeight;
  const domB = sumB / totalWeight;

  // Blend 87% deep obsidian (#0e1017 = 14,16,23) + 13% cover dominant color -> dark cohesive surface.
  const sr = Math.round(clampNumber(14 * 0.87 + domR * 0.13, 10, 34));
  const sg = Math.round(clampNumber(16 * 0.87 + domG * 0.13, 11, 36));
  const sb = Math.round(clampNumber(23 * 0.87 + domB * 0.13, 15, 44));

  // Subtle ambient edge glow when Shadow ON (muted lift of cover tone, never neon).
  const gr = Math.round(clampNumber(domR * 0.62 + 72 * 0.38, 48, 220));
  const gg = Math.round(clampNumber(domG * 0.62 + 82 * 0.38, 48, 220));
  const gb = Math.round(clampNumber(domB * 0.62 + 108 * 0.38, 56, 232));

  return {
    surfaceHex: channelsToHex(sr, sg, sb),
    surfaceRgb: `${sr}, ${sg}, ${sb}`,
    glowRgb: `${gr}, ${gg}, ${gb}`,
    accentStart,
    accentEnd,
  };
}

export function computeReadingPercent(chaptersRead: number, totalChapters: number): number {
  if (!Number.isFinite(totalChapters) || totalChapters <= 0) return 0;
  if (!Number.isFinite(chaptersRead) || chaptersRead <= 0) return 0;
  return Math.round(clampNumber((chaptersRead / totalChapters) * 100, 0, 100));
}

export function resolveStaticDimensions(
  aspectRatio: FlexCardAspectRatio,
  preset: FlexCardStaticPreset
): { width: number; height: number } {
  const cfg = FLEX_CARD_RATIO_CONFIGS[aspectRatio];
  const shortEdge =
    preset === "720p" ? 720 : preset === "1080p" ? 1080 : preset === "2K" ? 1440 : 2160;
  let width: number;
  let height: number;
  if (cfg.ratioW >= cfg.ratioH) {
    height = shortEdge;
    width = Math.round((shortEdge * cfg.ratioW) / cfg.ratioH);
  } else {
    width = shortEdge;
    height = Math.round((shortEdge * cfg.ratioH) / cfg.ratioW);
  }
  return {
    width: width % 2 === 0 ? width : width + 1,
    height: height % 2 === 0 ? height : height + 1,
  };
}

export function resolvePreviewDimensions(
  aspectRatio: FlexCardAspectRatio,
  maxContainerWidth: number,
  maxContainerHeight = 440
): { width: number; height: number } {
  const cfg = FLEX_CARD_RATIO_CONFIGS[aspectRatio];
  const capW = Math.min(cfg.previewMaxWidth, Math.max(200, maxContainerWidth));
  const capH = Math.min(cfg.previewMaxHeight, Math.max(180, maxContainerHeight));
  const ratio = cfg.ratioW / cfg.ratioH;
  let width = capW;
  let height = width / ratio;
  if (height > capH) {
    height = capH;
    width = height * ratio;
  }
  return {
    width: Math.round(width),
    height: Math.round(height),
  };
}

export function resolveFlexCardRenderState(
  state: FlexCardComposerState
): FlexCardResolvedRenderState {
  const cfg = FLEX_CARD_RATIO_CONFIGS[state.aspectRatio];
  const title = state.title.trim() || "Untitled Manga";
  const seen = new Set<string>();
  const cleanTags: string[] = [];
  for (const raw of state.selectedTags) {
    const trimmed = raw.trim();
    if (!trimmed) continue;
    const key = trimmed.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    cleanTags.push(trimmed);
  }
  const coverTransform: FlexCardCoverTransform = {
    zoom: clampNumber(state.coverTransform.zoom, 1, 2.5),
    panX: clampNumber(state.coverTransform.panX, -1, 1),
    panY: clampNumber(state.coverTransform.panY, -1, 1),
  };
  const basePalette = state.surfacePalette ?? DEFAULT_FLEX_SURFACE_PALETTE;
  const { accentStart, accentEnd } = buildAccentGradient(
    state.accentHex ?? basePalette.accentStart
  );

  return {
    aspectRatio: state.aspectRatio,
    group: cfg.group,
    direction: cfg.direction,
    shadowEnabled: Boolean(state.shadowEnabled),
    title,
    selectedTags: cleanTags,
    totalChapters: Math.max(0, Math.floor(Number.isFinite(state.totalChapters) ? state.totalChapters : 0)),
    chaptersRead: Math.max(0, Math.floor(Number.isFinite(state.chaptersRead) ? state.chaptersRead : 0)),
    readingPercent: computeReadingPercent(state.chaptersRead, state.totalChapters),
    personalNote: state.personalNote.trim(),
    coverTransform,
    surfacePalette: {
      surfaceHex: basePalette.surfaceHex,
      surfaceRgb: basePalette.surfaceRgb,
      glowRgb: basePalette.glowRgb,
      accentStart,
      accentEnd,
    },
  };
}

/**
 * Single source of truth layout engine shared verbatim by `FlexCard.svelte` (DOM) and
 * `renderFlexCardToContext()` (Canvas2D / OffscreenCanvas export).
 *
 * When `shadowEnabled` is true, outer safe padding is reserved inside `(outerWidth, outerHeight)`
 * so the multi-layer outer drop shadow & ambient glow are never clipped in PNG exports while
 * keeping the exact target aspect ratio. When `shadowEnabled` is false, padding is strictly 0.
 */
export function computeFlexCardLayout(
  outerWidth: number,
  outerHeight: number,
  aspectRatio: FlexCardAspectRatio,
  shadowEnabled: boolean
): FlexCardLayoutMetrics {
  const cfg = FLEX_CARD_RATIO_CONFIGS[aspectRatio];
  const safeOuterW = Math.max(120, Math.round(outerWidth));
  const safeOuterH = Math.max(120, Math.round(outerHeight));
  const outerShort = Math.min(safeOuterW, safeOuterH);

  let padLeft = 0;
  let padRight = 0;
  let padTop = 0;
  let padBottom = 0;
  let cardX = 0;
  let cardY = 0;
  let cardW = safeOuterW;
  let cardH = safeOuterH;

  if (shadowEnabled) {
    const reqPadX = Math.round(outerShort * 0.088);
    const reqPadTop = Math.round(outerShort * 0.072);
    const reqPadBottom = Math.round(outerShort * 0.112);
    const availW = Math.max(64, safeOuterW - reqPadX * 2);
    const availH = Math.max(64, safeOuterH - reqPadTop - reqPadBottom);
    const scale = Math.min(availW / safeOuterW, availH / safeOuterH);
    cardW = Math.round(safeOuterW * scale);
    cardH = Math.round(safeOuterH * scale);
    cardX = Math.round((safeOuterW - cardW) / 2);
    cardY = reqPadTop + Math.round((availH - cardH) / 2);
    padLeft = cardX;
    padRight = Math.max(0, safeOuterW - cardX - cardW);
    padTop = cardY;
    padBottom = Math.max(0, safeOuterH - cardY - cardH);
  }

  const shortEdge = Math.min(cardW, cardH);
  const cardRadius = Math.round(shortEdge * 0.044);
  const padX = Math.round(shortEdge * cfg.padScale);
  const padY = Math.round(shortEdge * cfg.padScale);

  const shadow: FlexCardShadowMetrics = {
    enabled: shadowEnabled,
    padLeft,
    padRight,
    padTop,
    padBottom,
    keyOffsetY: shadowEnabled ? shortEdge * 0.026 : 0,
    keyBlur: shadowEnabled ? shortEdge * 0.056 : 0,
    keyColor: "rgba(0, 0, 0, 0.56)",
    contactOffsetY: shadowEnabled ? shortEdge * 0.008 : 0,
    contactBlur: shadowEnabled ? shortEdge * 0.020 : 0,
    contactColor: "rgba(0, 0, 0, 0.34)",
    glowBlur: shadowEnabled ? shortEdge * 0.042 : 0,
    glowAlpha: shadowEnabled ? 0.24 : 0,
  };

  // Top-right pinned RtMaga brand badge metrics (Rule 2: fixed offset, always contrast-safe).
  const brandInsetTop = Math.round(shortEdge * 0.034);
  const brandInsetRight = Math.round(shortEdge * 0.034);
  const brandIconSize = shortEdge * 0.042;
  const brandFontSize = shortEdge * 0.030;
  const brandPadX = shortEdge * 0.022;
  const brandPadY = shortEdge * 0.012;
  const brandGap = shortEdge * 0.014;
  const brandPillHeight = brandIconSize + brandPadY * 2;

  // Cover & Info zone split rects (relative to cardRect origin).
  let coverRect: FlexCardRect;
  let infoRect: FlexCardRect;
  let infoContentTopPad: number;
  let infoContentBottomPad: number;
  let infoContentPadX: number;

  if (cfg.direction === "row") {
    const coverW = Math.round(cardW * cfg.coverBleedPct);
    const infoX = Math.round(cardW * cfg.infoStartPct);
    coverRect = { x: 0, y: 0, width: coverW, height: cardH, radius: 0 };
    infoRect = { x: infoX, y: 0, width: cardW - infoX, height: cardH, radius: 0 };
    infoContentPadX = Math.round(padX * 0.92);
    // Reserve strict top clearance so right-column title never touches top-right RtMaga pill.
    infoContentTopPad = Math.round(brandInsetTop + brandPillHeight + shortEdge * 0.034);
    infoContentBottomPad = padY;
  } else {
    const coverH = Math.round(cardH * cfg.coverBleedPct);
    const infoY = Math.round(cardH * cfg.infoStartPct);
    coverRect = { x: 0, y: 0, width: cardW, height: coverH, radius: 0 };
    infoRect = { x: 0, y: infoY, width: cardW, height: cardH - infoY, radius: 0 };
    infoContentPadX = padX;
    infoContentTopPad = Math.round(shortEdge * (aspectRatio === "16:9" ? 0.018 : 0.024));
    infoContentBottomPad = padY;
  }

  const infoContentWidth = Math.max(48, infoRect.width - infoContentPadX * 2);

  // Typography & control metrics (Vietnamese diacritic-safe line-heights >= 1.28 / 1.34).
  const titleFontSize = shortEdge * cfg.titleScale;
  const titleLineHeight = titleFontSize * 1.28;
  const titlePadBlock = titleFontSize * 0.08;

  const progressFontSize = shortEdge * cfg.progressFontScale;
  const progressIconSize = progressFontSize * 1.18;
  const progressBarHeight = Math.max(4, shortEdge * 0.016);
  const progressRowGap = shortEdge * 0.020;

  const tagFontSize = shortEdge * cfg.tagFontScale;
  const tagPadX = tagFontSize * 0.72;
  const tagHeight = tagFontSize * 1.85;
  const tagGap = tagFontSize * 0.42;

  const commentFontSize = shortEdge * cfg.commentFontScale;
  const commentLineHeight = commentFontSize * 1.34;
  const avatarSize = Math.round(shortEdge * 0.068);
  const reviewPadX = Math.round(shortEdge * 0.028);
  const reviewPadY = Math.round(shortEdge * 0.022);
  const reviewGap = Math.round(shortEdge * 0.024);
  const reviewRadius = Math.round(shortEdge * 0.028);
  const sectionGap = Math.round(shortEdge * (aspectRatio === "16:9" ? 0.020 : 0.024));

  return {
    aspectRatio,
    group: cfg.group,
    direction: cfg.direction,
    outerWidth: safeOuterW,
    outerHeight: safeOuterH,
    cardRect: {
      x: cardX,
      y: cardY,
      width: cardW,
      height: cardH,
      radius: cardRadius,
    },
    shadow,
    shortEdge,
    padX,
    padY,
    coverRect,
    infoRect,
    brandInsetTop,
    brandInsetRight,
    brandIconSize,
    brandFontSize,
    brandPadX,
    brandPadY,
    brandGap,
    brandPillHeight,
    infoContentTopPad,
    infoContentBottomPad,
    infoContentPadX,
    infoContentWidth,
    titleFontSize,
    titleLineHeight,
    titlePadBlock,
    progressIconSize,
    progressFontSize,
    progressBarHeight,
    progressRowGap,
    tagFontSize,
    tagHeight,
    tagPadX,
    tagGap,
    maxVisibleTags: cfg.maxVisibleTags,
    commentFontSize,
    commentLineHeight,
    maxCommentLines: cfg.maxCommentLines,
    avatarSize,
    reviewPadX,
    reviewPadY,
    reviewGap,
    reviewRadius,
    sectionGap,
    scrimStops: cfg.scrimStops,
  };
}

/**
 * Builds the exact CSS `linear-gradient(...)` string for the cover-to-info scrim matching
 * `renderFlexCardToContext()` stop-for-stop. Active regardless of Shadow ON/OFF.
 */
export function buildFlexCardScrimCss(
  layout: FlexCardLayoutMetrics,
  palette: FlexCardSurfacePalette
): string {
  const [s0, s1, s2, s3] = layout.scrimStops;
  const dir = layout.direction === "row" ? "90deg" : "180deg";
  const rgb = palette.surfaceRgb;
  const p = (v: number) => `${(v * 100).toFixed(1)}%`;
  return `linear-gradient(${dir}, rgba(${rgb}, 0) 0%, rgba(${rgb}, 0) ${p(s0)}, rgba(${rgb}, 0.28) ${p(s1)}, rgba(${rgb}, 0.74) ${p(s2)}, rgba(${rgb}, 0.96) ${p(s3)}, rgb(${rgb}) 100%)`;
}

/**
 * Builds the exact CSS `box-shadow` string replicating the multi-layer Canvas2D shadow when
 * Shadow is ON, or `"none"` when Shadow is OFF.
 */
export function buildFlexCardOuterShadowCss(
  layout: FlexCardLayoutMetrics,
  palette: FlexCardSurfacePalette
): string {
  const { shadow } = layout;
  if (!shadow.enabled) return "none";
  return [
    `0 ${shadow.keyOffsetY.toFixed(2)}px ${shadow.keyBlur.toFixed(2)}px ${shadow.keyColor}`,
    `0 ${shadow.contactOffsetY.toFixed(2)}px ${shadow.contactBlur.toFixed(2)}px ${shadow.contactColor}`,
    `0 0 ${shadow.glowBlur.toFixed(2)}px rgba(${palette.glowRgb}, ${shadow.glowAlpha})`,
  ].join(", ");
}

/**
 * Computes source crop rectangle (`object-fit: cover` + zoom + panX/panY) so DOM preview and
 * Canvas2D/OffscreenCanvas export match frame-for-frame with zero stretching.
 */
export function computeCoverCropRect(
  imgWidth: number,
  imgHeight: number,
  boxWidth: number,
  boxHeight: number,
  transform: FlexCardCoverTransform
): { sx: number; sy: number; sw: number; sh: number } {
  const safeImgW = Math.max(1, imgWidth);
  const safeImgH = Math.max(1, imgHeight);
  const boxRatio = Math.max(0.01, boxWidth / Math.max(1, boxHeight));
  const imgRatio = safeImgW / safeImgH;
  const zoom = clampNumber(transform.zoom, 1, 2.5);
  const panX = clampNumber(transform.panX, -1, 1);
  const panY = clampNumber(transform.panY, -1, 1);

  let baseW = safeImgW;
  let baseH = safeImgH;
  if (imgRatio > boxRatio) {
    baseW = safeImgH * boxRatio;
  } else {
    baseH = safeImgW / boxRatio;
  }

  const sw = baseW / zoom;
  const sh = baseH / zoom;
  const maxOffsetX = Math.max(0, (safeImgW - sw) / 2);
  const maxOffsetY = Math.max(0, (safeImgH - sh) / 2);
  const sx = (safeImgW - sw) / 2 - panX * maxOffsetX;
  const sy = (safeImgH - sh) / 2 - panY * maxOffsetY;

  return {
    sx: clampNumber(sx, 0, Math.max(0, safeImgW - sw)),
    sy: clampNumber(sy, 0, Math.max(0, safeImgH - sh)),
    sw,
    sh,
  };
}

// ---------------------------------------------------------------------------
// Grapheme-Safe Text Measurement, Wrapping & Deterministic Tag-Row Packing
// ---------------------------------------------------------------------------

export const FLEX_CARD_FONT_STACK =
  '"Segoe UI Variable", "Inter", system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, "Noto Sans", sans-serif';

type GraphemeSegmenterLike = {
  segment(input: string): Iterable<{ segment: string }>;
};

const cachedSegmenter: GraphemeSegmenterLike | null = (() => {
  try {
    const intlObj = Intl as unknown as {
      Segmenter?: new (
        locales?: string | string[],
        options?: { granularity: "grapheme" }
      ) => GraphemeSegmenterLike;
    };
    if (typeof intlObj.Segmenter === "function") {
      return new intlObj.Segmenter(undefined, { granularity: "grapheme" });
    }
  } catch {
    // Fallback to code-point splitting when Intl.Segmenter is unavailable.
  }
  return null;
})();

/**
 * Splits a string into user-perceived grapheme clusters after NFC normalization so Vietnamese
 * stacked diacritics (`Ệ`, `Ẫ`, `Ở`, `Ứ`, `Ỷ`) are never torn mid-character on truncation.
 */
export function splitGraphemes(text: string): string[] {
  const nfc = text.normalize("NFC");
  if (cachedSegmenter) {
    const out: string[] = [];
    for (const seg of cachedSegmenter.segment(nfc)) {
      out.push(seg.segment);
    }
    return out;
  }
  return Array.from(nfc);
}

export function truncateTextToWidth(
  text: string,
  maxWidth: number,
  measureWidth: (s: string) => number
): string {
  const clean = text.trim();
  if (!clean) return "";
  if (measureWidth(clean) <= maxWidth) return clean;
  const ellipsis = "…";
  const graphemes = splitGraphemes(clean);
  while (graphemes.length > 0 && measureWidth(`${graphemes.join("").trimEnd()}${ellipsis}`) > maxWidth) {
    graphemes.pop();
  }
  const prefix = graphemes.join("").trimEnd();
  return prefix ? `${prefix}${ellipsis}` : ellipsis;
}

export function wrapTextLines(
  text: string,
  maxWidth: number,
  maxLines: number,
  measureWidth: (s: string) => number
): string[] {
  const clean = text.normalize("NFC").replace(/\s+/g, " ").trim();
  if (!clean || maxLines <= 0 || maxWidth <= 0) return [];

  const words = clean.split(" ");
  const lines: string[] = [];
  let current = "";

  for (let i = 0; i < words.length; i += 1) {
    const word = words[i];
    const candidate = current ? `${current} ${word}` : word;
    if (measureWidth(candidate) <= maxWidth) {
      current = candidate;
      continue;
    }

    if (!current) {
      // Single unbroken token (CJK or ultra-long word): break on grapheme boundaries.
      const graphemes = splitGraphemes(word);
      let chunk = "";
      for (const g of graphemes) {
        if (measureWidth(chunk + g) > maxWidth && chunk) {
          lines.push(chunk);
          if (lines.length >= maxLines) {
            lines[maxLines - 1] = truncateTextToWidth(
              `${lines[maxLines - 1]}${g}`,
              maxWidth,
              measureWidth
            );
            return lines;
          }
          chunk = g;
        } else {
          chunk += g;
        }
      }
      current = chunk;
    } else {
      lines.push(current);
      if (lines.length >= maxLines) {
        lines[maxLines - 1] = truncateTextToWidth(
          `${lines[maxLines - 1]} ${word}`,
          maxWidth,
          measureWidth
        );
        return lines;
      }
      current = word;
    }
  }

  if (current) {
    if (lines.length >= maxLines) {
      lines[maxLines - 1] = truncateTextToWidth(
        `${lines[maxLines - 1]} ${current}`,
        maxWidth,
        measureWidth
      );
    } else if (measureWidth(current) > maxWidth) {
      lines.push(truncateTextToWidth(current, maxWidth, measureWidth));
    } else {
      lines.push(current);
    }
  }

  return lines.slice(0, maxLines);
}

/**
 * Deterministic single-row tag packer shared by DOM (`FlexCard.svelte`) and Canvas2D export.
 * Caps visible tags by both variant cap and measured pixel width, collapsing all overflow into
 * a single `+{N}` chip with zero wrapping and zero mid-chip clipping.
 */
export function computeTagRowLayout(
  tags: readonly string[],
  maxRowWidth: number,
  pillPadX: number,
  gapX: number,
  maxVisibleCap: number,
  measureWidth: (s: string) => number
): FlexCardTagRowLayout {
  const cleanTags = tags.map((t) => t.trim()).filter((t) => t.length > 0);
  if (cleanTags.length === 0 || maxRowWidth <= 0 || maxVisibleCap <= 0) {
    return { chips: [], visibleTags: [], overflowCount: 0 };
  }

  const total = cleanTags.length;
  const maxTry = Math.min(total, maxVisibleCap);
  const measureChip = (label: string) => Math.ceil(measureWidth(label) + pillPadX * 2);
  const measureOverflow = (remaining: number) => measureChip(`+${remaining}`);

  const chips: FlexCardTagChipLayout[] = [];
  const visibleTags: string[] = [];
  let usedW = 0;

  for (let i = 0; i < maxTry; i += 1) {
    const tag = cleanTags[i];
    const remainingAfter = total - (i + 1);
    const trailingReserve = remainingAfter > 0 ? gapX + measureOverflow(remainingAfter) : 0;
    const rawW = measureChip(tag);

    if (i === 0) {
      const availForFirst = Math.max(pillPadX * 2 + 12, maxRowWidth - trailingReserve);
      if (rawW <= availForFirst) {
        chips.push({ label: tag, width: rawW, isOverflow: false });
        visibleTags.push(tag);
        usedW = rawW;
      } else {
        const innerMax = Math.max(8, availForFirst - pillPadX * 2);
        const truncated = truncateTextToWidth(tag, innerMax, measureWidth);
        const truncW = Math.min(availForFirst, measureChip(truncated));
        chips.push({ label: truncated, width: truncW, isOverflow: false });
        visibleTags.push(truncated);
        usedW = truncW;
        // First tag consumed the full budget; collapse remaining tags into +N.
        break;
      }
      continue;
    }

    const perTagCap = maxRowWidth * 0.54;
    let label = tag;
    let chipW = rawW;
    if (chipW > perTagCap) {
      const innerMax = Math.max(8, perTagCap - pillPadX * 2);
      label = truncateTextToWidth(tag, innerMax, measureWidth);
      chipW = Math.min(perTagCap, measureChip(label));
    }

    if (usedW + gapX + chipW + trailingReserve <= maxRowWidth) {
      chips.push({ label, width: chipW, isOverflow: false });
      visibleTags.push(label);
      usedW += gapX + chipW;
    } else {
      break;
    }
  }

  const overflowCount = Math.max(0, total - visibleTags.length);
  if (overflowCount > 0) {
    const overflowLabel = `+${overflowCount}`;
    chips.push({
      label: overflowLabel,
      width: measureChip(overflowLabel),
      isOverflow: true,
    });
  }

  return { chips, visibleTags, overflowCount };
}

/**
 * Creates a cached offscreen Canvas2D text measurer for DOM components so `FlexCard.svelte`
 * uses the exact same pixel metrics as `renderFlexCardToContext()`.
 */
let sharedMeasureCtx: CanvasRenderingContext2D | null | undefined;
export function measureFlexTextWidth(text: string, fontSpec: string): number {
  if (sharedMeasureCtx === undefined && typeof document !== "undefined") {
    try {
      const canvas = document.createElement("canvas");
      sharedMeasureCtx = canvas.getContext("2d");
    } catch {
      sharedMeasureCtx = null;
    }
  }
  if (sharedMeasureCtx) {
    sharedMeasureCtx.font = fontSpec;
    return sharedMeasureCtx.measureText(text).width;
  }
  const match = fontSpec.match(/(\d+(?:\.\d+)?)px/);
  const size = match ? Number(match[1]) : 14;
  return splitGraphemes(text).length * size * 0.56;
}

export function buildFlexCardFilename(title: string): string {
  const slug = title
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^A-Za-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 40)
    .toLowerCase();
  const base = slug || "manga";
  return `rtmaga_${base}_flex.png`;
}

/**
 * Packs PNG media bytes with a length-prefixed UTF-8 JSON metadata header expected by Rust's
 * `save_flex_card_media`, `copy_flex_card_to_clipboard`, and `share_flex_card_media` IPC commands.
 */
export function packMediaBinaryEnvelope(
  fileName: string,
  mimeType: "image/png",
  mediaBytes: Uint8Array
): Uint8Array<ArrayBuffer> {
  const metaJson = JSON.stringify({ fileName, mimeType });
  const metaBytes = new TextEncoder().encode(metaJson);
  const buffer = new ArrayBuffer(4 + metaBytes.byteLength + mediaBytes.byteLength);
  const out = new Uint8Array(buffer);
  const view = new DataView(buffer);
  view.setUint32(0, metaBytes.byteLength >>> 0, true);
  out.set(metaBytes, 4);
  out.set(mediaBytes, 4 + metaBytes.byteLength);
  return out;
}

// ---------------------------------------------------------------------------
// Unified Canvas2D / OffscreenCanvas Static PNG Renderer
// ---------------------------------------------------------------------------

export type FlexCanvasContext = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
export type FlexImageDrawable = ImageBitmap | HTMLImageElement | null;

function traceRoundedRect(
  ctx: FlexCanvasContext,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const radius = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.lineTo(x + w - radius, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + radius);
  ctx.lineTo(x + w, y + h - radius);
  ctx.quadraticCurveTo(x + w, y + h, x + w - radius, y + h);
  ctx.lineTo(x + radius, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - radius);
  ctx.lineTo(x, y + radius);
  ctx.quadraticCurveTo(x, y, x + radius, y);
  ctx.closePath();
}

function drawRtMagaBrandMark(
  ctx: FlexCanvasContext,
  x: number,
  y: number,
  size: number,
  accentHex: string
): void {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(size / 100, size / 100);

  // Dark squircle container
  traceRoundedRect(ctx, 3, 3, 94, 94, 24);
  ctx.fillStyle = "#181a24";
  ctx.fill();

  traceRoundedRect(ctx, 4.25, 4.25, 91.5, 91.5, 22.75);
  ctx.strokeStyle = "rgba(255, 255, 255, 0.18)";
  ctx.lineWidth = 2;
  ctx.stroke();

  // Open-book paper shell (exact RtMagaLogo.svelte geometry)
  ctx.beginPath();
  ctx.moveTo(21, 31.8);
  ctx.bezierCurveTo(21, 28.4, 24.7, 26.4, 27.6, 28.2);
  ctx.lineTo(50, 41.8);
  ctx.lineTo(72.4, 28.2);
  ctx.bezierCurveTo(75.3, 26.4, 79, 28.4, 79, 31.8);
  ctx.lineTo(79, 61.2);
  ctx.bezierCurveTo(79, 61.9, 78.5, 62.5, 77.8, 62.7);
  ctx.bezierCurveTo(69.1, 64.9, 60.4, 68.7, 52.8, 73.7);
  ctx.lineTo(52.8, 53.6);
  ctx.lineTo(50, 51.9);
  ctx.lineTo(47.2, 53.6);
  ctx.lineTo(47.2, 73.7);
  ctx.bezierCurveTo(39.6, 68.7, 30.9, 64.9, 22.2, 62.7);
  ctx.bezierCurveTo(21.5, 62.5, 21, 61.9, 21, 61.2);
  ctx.closePath();
  ctx.fillStyle = "#f8fafc";
  ctx.fill();

  // Central spine ink cut
  ctx.beginPath();
  ctx.moveTo(49.5, 52.7);
  ctx.lineTo(75.6, 37.6);
  ctx.lineTo(75.6, 41.5);
  ctx.lineTo(53.4, 54.4);
  ctx.lineTo(53.4, 73.7);
  ctx.lineTo(49.5, 73.7);
  ctx.closePath();
  ctx.fillStyle = "#0b0d14";
  ctx.fill();

  // Dynamic accent right page panel
  ctx.beginPath();
  ctx.moveTo(53.4, 54.4);
  ctx.lineTo(75.6, 41.5);
  ctx.lineTo(75.6, 60.2);
  ctx.bezierCurveTo(68.1, 62.5, 60.6, 66.2, 53.4, 70.9);
  ctx.closePath();
  ctx.fillStyle = accentHex;
  ctx.fill();

  ctx.restore();
}

/**
 * Draws a crisp open-book stroke icon (matching Lucide `BookOpen`) for Rule 4.
 */
function drawBookOpenIcon(
  ctx: FlexCanvasContext,
  x: number,
  y: number,
  size: number,
  strokeColor: string
): void {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(size / 24, size / 24);
  ctx.strokeStyle = strokeColor;
  ctx.lineWidth = 2.1;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  // Center spine
  ctx.beginPath();
  ctx.moveTo(12, 7);
  ctx.lineTo(12, 21);
  ctx.stroke();

  // Left + right pages
  ctx.beginPath();
  ctx.moveTo(3, 18);
  ctx.bezierCurveTo(2.45, 18, 2, 17.55, 2, 17);
  ctx.lineTo(2, 4);
  ctx.bezierCurveTo(2, 3.45, 2.45, 3, 3, 3);
  ctx.lineTo(8, 3);
  ctx.bezierCurveTo(10.2, 3, 12, 4.8, 12, 7);
  ctx.bezierCurveTo(12, 4.8, 13.8, 3, 16, 3);
  ctx.lineTo(21, 3);
  ctx.bezierCurveTo(21.55, 3, 22, 3.45, 22, 4);
  ctx.lineTo(22, 17);
  ctx.bezierCurveTo(22, 17.55, 21.55, 18, 21, 18);
  ctx.lineTo(15, 18);
  ctx.bezierCurveTo(13.34, 18, 12, 19.34, 12, 21);
  ctx.bezierCurveTo(12, 19.34, 10.66, 18, 9, 18);
  ctx.closePath();
  ctx.stroke();

  ctx.restore();
}

/**
 * Draws a circular user avatar (image crop or clean minimalist silhouette fallback) for Rule 6.
 */
function drawCircularAvatar(
  ctx: FlexCanvasContext,
  cx: number,
  cy: number,
  diameter: number,
  avatarImage: FlexImageDrawable,
  accentStart: string
): void {
  const radius = diameter / 2;
  ctx.save();
  ctx.beginPath();
  ctx.arc(cx, cy, radius, 0, Math.PI * 2);
  ctx.closePath();
  ctx.clip();

  if (avatarImage) {
    const srcW = "naturalWidth" in avatarImage ? avatarImage.naturalWidth : avatarImage.width;
    const srcH = "naturalHeight" in avatarImage ? avatarImage.naturalHeight : avatarImage.height;
    const crop = computeCoverCropRect(srcW, srcH, diameter, diameter, {
      zoom: 1,
      panX: 0,
      panY: 0,
    });
    ctx.drawImage(
      avatarImage,
      crop.sx,
      crop.sy,
      crop.sw,
      crop.sh,
      cx - radius,
      cy - radius,
      diameter,
      diameter
    );
  } else {
    const bgGrad = ctx.createLinearGradient(cx - radius, cy - radius, cx + radius, cy + radius);
    bgGrad.addColorStop(0, "rgba(255, 255, 255, 0.15)");
    bgGrad.addColorStop(1, "rgba(255, 255, 255, 0.05)");
    ctx.fillStyle = bgGrad;
    ctx.fillRect(cx - radius, cy - radius, diameter, diameter);

    // Minimalist user silhouette (head + shoulders)
    ctx.fillStyle = "rgba(248, 250, 252, 0.78)";
    ctx.beginPath();
    ctx.arc(cx, cy - radius * 0.18, radius * 0.30, 0, Math.PI * 2);
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy + radius * 0.74, radius * 0.56, Math.PI * 1.12, Math.PI * 1.88);
    ctx.closePath();
    ctx.fill();

    // Subtle accent top dot highlight
    ctx.fillStyle = accentStart;
    ctx.globalAlpha = 0.22;
    ctx.fillRect(cx - radius, cy - radius, diameter, radius * 0.25);
    ctx.globalAlpha = 1;
  }
  ctx.restore();

  // Crisp circular ring border
  ctx.save();
  ctx.beginPath();
  ctx.arc(cx, cy, radius - 0.5, 0, Math.PI * 2);
  ctx.strokeStyle = "rgba(255, 255, 255, 0.22)";
  ctx.lineWidth = Math.max(1, diameter * 0.032);
  ctx.stroke();
  ctx.restore();
}

function drawBaselineLine(
  ctx: FlexCanvasContext,
  text: string,
  x: number,
  topY: number,
  fontSize: number
): void {
  const metrics = ctx.measureText(text) as TextMetrics & { actualBoundingBoxAscent?: number };
  const measuredAscent =
    typeof metrics.actualBoundingBoxAscent === "number" && metrics.actualBoundingBoxAscent > 0
      ? metrics.actualBoundingBoxAscent
      : fontSize * 0.84;
  // Diacritic headroom prevents Vietnamese stacked accents (Ệ, Ẫ, Ở) from colliding with clip bounds.
  const baselineY = topY + Math.max(measuredAscent, fontSize * 0.86) + fontSize * 0.10;
  ctx.fillText(text, x, baselineY);
}

/**
 * Renders the unified Flex Card to a 2D canvas context with 1:1 parity against `FlexCard.svelte`.
 *
 * - Shadow ON: renders multi-layer outer elevation drop shadow & subtle ambient edge glow BEFORE
 *   clipping the card inside its safe-padded canvas bounds (zero shadow clipping).
 * - Shadow OFF: renders crisp flat card flush to canvas bounds while keeping the inner cover-to-info
 *   gradient scrim active for legibility.
 */
export function renderFlexCardToContext(
  ctx: FlexCanvasContext,
  coverImage: FlexImageDrawable,
  payload: FlexCardRenderPayload,
  avatarImage: FlexImageDrawable = null
): void {
  const { resolved, width, height } = payload;
  const layout = computeFlexCardLayout(width, height, resolved.aspectRatio, resolved.shadowEnabled);
  const { cardRect, shadow, coverRect, infoRect } = layout;
  const palette = resolved.surfacePalette;

  ctx.clearRect(0, 0, width, height);

  // 1. Pre-clip outer elevation drop shadow + subtle ambient edge glow (strictly Shadow ON only).
  if (shadow.enabled) {
    // Pass A: Subtle ambient cover-echo edge glow
    ctx.save();
    ctx.shadowColor = `rgba(${palette.glowRgb}, ${shadow.glowAlpha})`;
    ctx.shadowBlur = shadow.glowBlur;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = 0;
    traceRoundedRect(ctx, cardRect.x, cardRect.y, cardRect.width, cardRect.height, cardRect.radius);
    ctx.fillStyle = palette.surfaceHex;
    ctx.fill();
    ctx.restore();

    // Pass B: Soft wide elevation key drop shadow
    ctx.save();
    ctx.shadowColor = shadow.keyColor;
    ctx.shadowBlur = shadow.keyBlur;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = shadow.keyOffsetY;
    traceRoundedRect(ctx, cardRect.x, cardRect.y, cardRect.width, cardRect.height, cardRect.radius);
    ctx.fillStyle = palette.surfaceHex;
    ctx.fill();
    ctx.restore();

    // Pass C: Tight contact shadow for crisp corner lift
    ctx.save();
    ctx.shadowColor = shadow.contactColor;
    ctx.shadowBlur = shadow.contactBlur;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = shadow.contactOffsetY;
    traceRoundedRect(ctx, cardRect.x, cardRect.y, cardRect.width, cardRect.height, cardRect.radius);
    ctx.fillStyle = palette.surfaceHex;
    ctx.fill();
    ctx.restore();
  }

  // 2. Clipped card surface (translated to cardRect origin for clean local coordinates).
  ctx.save();
  traceRoundedRect(ctx, cardRect.x, cardRect.y, cardRect.width, cardRect.height, cardRect.radius);
  ctx.clip();
  ctx.translate(cardRect.x, cardRect.y);

  // 2a. Cohesive dark base surface
  ctx.fillStyle = palette.surfaceHex;
  ctx.fillRect(0, 0, cardRect.width, cardRect.height);

  // 2b. Rule 1: Dominant cover art (`object-cover`, zero stretch)
  ctx.save();
  ctx.beginPath();
  ctx.rect(coverRect.x, coverRect.y, coverRect.width, coverRect.height);
  ctx.clip();

  if (coverImage) {
    const srcW = "naturalWidth" in coverImage ? coverImage.naturalWidth : coverImage.width;
    const srcH = "naturalHeight" in coverImage ? coverImage.naturalHeight : coverImage.height;
    const crop = computeCoverCropRect(
      srcW,
      srcH,
      coverRect.width,
      coverRect.height,
      resolved.coverTransform
    );
    ctx.drawImage(
      coverImage,
      crop.sx,
      crop.sy,
      crop.sw,
      crop.sh,
      coverRect.x,
      coverRect.y,
      coverRect.width,
      coverRect.height
    );
  } else {
    // Graceful atmospheric dark fallback when cover art is missing
    const fallbackGrad = ctx.createRadialGradient(
      coverRect.x + coverRect.width * 0.45,
      coverRect.y + coverRect.height * 0.42,
      0,
      coverRect.x + coverRect.width * 0.5,
      coverRect.y + coverRect.height * 0.5,
      Math.max(coverRect.width, coverRect.height) * 0.8
    );
    fallbackGrad.addColorStop(0, "rgba(148, 163, 184, 0.16)");
    fallbackGrad.addColorStop(1, "rgba(15, 17, 25, 0.92)");
    ctx.fillStyle = fallbackGrad;
    ctx.fillRect(coverRect.x, coverRect.y, coverRect.width, coverRect.height);

    // Low-opacity centered RtMaga watermark inside fallback cover zone
    const wmSize = Math.min(coverRect.width, coverRect.height) * 0.24;
    ctx.save();
    ctx.globalAlpha = 0.22;
    drawRtMagaBrandMark(
      ctx,
      coverRect.x + (coverRect.width - wmSize) / 2,
      coverRect.y + (coverRect.height - wmSize) / 2,
      wmSize,
      palette.accentStart
    );
    ctx.restore();
  }
  ctx.restore();

  // 2c. Soft dark gradient scrim blending cover seamlessly into info surface (ALWAYS ON, even Shadow OFF)
  const [s0, s1, s2, s3] = layout.scrimStops;
  const scrim =
    layout.direction === "row"
      ? ctx.createLinearGradient(0, 0, cardRect.width, 0)
      : ctx.createLinearGradient(0, 0, 0, cardRect.height);
  scrim.addColorStop(0, `rgba(${palette.surfaceRgb}, 0)`);
  scrim.addColorStop(s0, `rgba(${palette.surfaceRgb}, 0)`);
  scrim.addColorStop(s1, `rgba(${palette.surfaceRgb}, 0.28)`);
  scrim.addColorStop(s2, `rgba(${palette.surfaceRgb}, 0.74)`);
  scrim.addColorStop(s3, `rgba(${palette.surfaceRgb}, 0.96)`);
  scrim.addColorStop(1, `rgb(${palette.surfaceRgb})`);
  ctx.fillStyle = scrim;
  ctx.fillRect(0, 0, cardRect.width, cardRect.height);

  // Subtle ambient corner depth inside card when Shadow ON
  if (shadow.enabled) {
    const cornerWash = ctx.createRadialGradient(
      cardRect.width * 0.92,
      cardRect.height * 0.08,
      0,
      cardRect.width * 0.92,
      cardRect.height * 0.08,
      layout.shortEdge * 0.75
    );
    cornerWash.addColorStop(0, `rgba(${palette.glowRgb}, 0.11)`);
    cornerWash.addColorStop(1, "rgba(0, 0, 0, 0)");
    ctx.fillStyle = cornerWash;
    ctx.fillRect(0, 0, cardRect.width, cardRect.height);
  }

  // 3. Info Stack Content (Rules 3, 4, 5, 6)
  const contentX = infoRect.x + layout.infoContentPadX;
  const contentW = layout.infoContentWidth;
  const infoBottomY = infoRect.y + infoRect.height - layout.infoContentBottomPad;

  // 3a. Pre-compute Bottom Review Block height so upper stack never overlaps it (Rule 6)
  const hasReview = resolved.personalNote.length > 0;
  let reviewLines: string[] = [];
  let reviewBoxH = 0;
  let reviewBoxY = infoBottomY;
  const reviewFontSpec = `italic 500 ${layout.commentFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;

  if (hasReview) {
    ctx.save();
    ctx.font = reviewFontSpec;
    const textMaxW = Math.max(
      32,
      contentW - layout.reviewPadX * 2 - layout.avatarSize - layout.reviewGap
    );
    reviewLines = wrapTextLines(
      resolved.personalNote,
      textMaxW,
      layout.maxCommentLines,
      (s) => ctx.measureText(s).width
    );
    const textBlockH = Math.max(
      layout.avatarSize,
      reviewLines.length * layout.commentLineHeight
    );
    reviewBoxH = textBlockH + layout.reviewPadY * 2;
    reviewBoxY = infoBottomY - reviewBoxH;
    ctx.restore();
  }

  let cursorY = infoRect.y + layout.infoContentTopPad;

  // 3b. Rule 3: Title Legibility (max 2 lines, ellipsis, Vietnamese diacritic-safe line-height)
  ctx.save();
  ctx.font = `800 ${layout.titleFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
  ctx.fillStyle = "#f8fafc";
  ctx.textAlign = "left";
  ctx.textBaseline = "alphabetic";
  const titleLines = wrapTextLines(resolved.title, contentW, 2, (s) => ctx.measureText(s).width);
  cursorY += layout.titlePadBlock;
  for (const line of titleLines) {
    drawBaselineLine(ctx, line, contentX, cursorY, layout.titleFontSize);
    cursorY += layout.titleLineHeight;
  }
  cursorY += layout.titlePadBlock + layout.sectionGap;
  ctx.restore();

  // 3c. Rule 4: Reading Progress Row (book icon + "{pct}%" + pill bar with dark track & accent gradient)
  ctx.save();
  const rowCenterY = cursorY + Math.max(layout.progressIconSize, layout.progressFontSize) / 2;
  drawBookOpenIcon(
    ctx,
    contentX,
    rowCenterY - layout.progressIconSize / 2,
    layout.progressIconSize,
    palette.accentStart
  );

  const pctText = `${resolved.readingPercent}%`;
  const pctFont = `700 ${layout.progressFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
  ctx.font = pctFont;
  const pctWidth = ctx.measureText(pctText).width;
  const pctX = contentX + layout.progressIconSize + layout.progressRowGap * 0.65;
  ctx.fillStyle = "#f8fafc";
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.fillText(pctText, pctX, rowCenterY + layout.progressFontSize * 0.04);

  const barX = pctX + pctWidth + layout.progressRowGap;
  const barW = Math.max(24, contentX + contentW - barX);
  const barH = layout.progressBarHeight;
  const barY = rowCenterY - barH / 2;

  // Dark pill track
  traceRoundedRect(ctx, barX, barY, barW, barH, barH / 2);
  ctx.fillStyle = "rgba(255, 255, 255, 0.14)";
  ctx.fill();

  // Accent gradient fill (0% -> empty, 1..4% -> min visible dot, 100% -> full pill)
  if (resolved.readingPercent > 0) {
    const rawFillW = (barW * resolved.readingPercent) / 100;
    const fillW = Math.min(barW, Math.max(barH, rawFillW));
    const fillGrad = ctx.createLinearGradient(barX, barY, barX + barW, barY);
    fillGrad.addColorStop(0, palette.accentStart);
    fillGrad.addColorStop(1, palette.accentEnd);
    ctx.save();
    traceRoundedRect(ctx, barX, barY, barW, barH, barH / 2);
    ctx.clip();
    traceRoundedRect(ctx, barX, barY, fillW, barH, barH / 2);
    ctx.fillStyle = fillGrad;
    ctx.fill();
    ctx.restore();
  }
  ctx.restore();

  cursorY += Math.max(layout.progressIconSize, layout.progressFontSize) + layout.sectionGap;

  // 3d. Rule 5: Bounded Tags Row + "+{N}" Overflow Pill (single non-wrapping row)
  const tagMaxY = hasReview ? reviewBoxY - layout.sectionGap * 0.6 : infoBottomY;
  if (resolved.selectedTags.length > 0 && cursorY + layout.tagHeight <= tagMaxY + 2) {
    ctx.save();
    const tagFont = `600 ${layout.tagFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
    ctx.font = tagFont;
    const rowLayout = computeTagRowLayout(
      resolved.selectedTags,
      contentW,
      layout.tagPadX,
      layout.tagGap,
      layout.maxVisibleTags,
      (s) => ctx.measureText(s).width
    );

    let tx = contentX;
    for (const chip of rowLayout.chips) {
      traceRoundedRect(ctx, tx, cursorY, chip.width, layout.tagHeight, layout.tagHeight / 2);
      ctx.fillStyle = chip.isOverflow
        ? "rgba(255, 255, 255, 0.15)"
        : "rgba(255, 255, 255, 0.085)";
      ctx.fill();
      ctx.strokeStyle = chip.isOverflow
        ? "rgba(255, 255, 255, 0.24)"
        : "rgba(255, 255, 255, 0.14)";
      ctx.lineWidth = Math.max(1, layout.shortEdge * 0.0014);
      ctx.stroke();

      ctx.font = chip.isOverflow
        ? `700 ${layout.tagFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`
        : tagFont;
      ctx.fillStyle = chip.isOverflow ? "#f8fafc" : "rgba(248, 250, 252, 0.88)";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(
        chip.label,
        tx + chip.width / 2,
        cursorY + layout.tagHeight / 2 + layout.tagFontSize * 0.03
      );
      tx += chip.width + layout.tagGap;
    }
    ctx.restore();
  }

  // 3e. Rule 6: Bottom Review Block (anchored bottom of info section; omitted cleanly if empty)
  if (hasReview && reviewLines.length > 0) {
    ctx.save();
    traceRoundedRect(ctx, contentX, reviewBoxY, contentW, reviewBoxH, layout.reviewRadius);
    ctx.fillStyle = "rgba(7, 9, 15, 0.58)";
    ctx.fill();
    ctx.strokeStyle = "rgba(255, 255, 255, 0.12)";
    ctx.lineWidth = Math.max(1, layout.shortEdge * 0.0015);
    ctx.stroke();

    const avatarCx = contentX + layout.reviewPadX + layout.avatarSize / 2;
    const avatarCy = reviewBoxY + reviewBoxH / 2;
    drawCircularAvatar(ctx, avatarCx, avatarCy, layout.avatarSize, avatarImage, palette.accentStart);

    const commentX = contentX + layout.reviewPadX + layout.avatarSize + layout.reviewGap;
    const commentBlockH = reviewLines.length * layout.commentLineHeight;
    let commentY = reviewBoxY + (reviewBoxH - commentBlockH) / 2;

    ctx.font = reviewFontSpec;
    ctx.fillStyle = "rgba(248, 250, 252, 0.88)";
    ctx.textAlign = "left";
    ctx.textBaseline = "alphabetic";
    for (const line of reviewLines) {
      drawBaselineLine(ctx, line, commentX, commentY, layout.commentFontSize);
      commentY += layout.commentLineHeight;
    }
    ctx.restore();
  }

  // 4. Rule 2: Fixed Top-Right RtMaga Brand Pill (pinned every aspect ratio, contrast-safe on bright art)
  ctx.save();
  const brandWordmark = "RtMaga";
  ctx.font = `700 ${layout.brandFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
  const brandTextW = ctx.measureText(brandWordmark).width;
  const brandPillW =
    layout.brandPadX * 2 + layout.brandIconSize + layout.brandGap + brandTextW;
  const brandPillX = cardRect.width - layout.brandInsetRight - brandPillW;
  const brandPillY = layout.brandInsetTop;

  traceRoundedRect(
    ctx,
    brandPillX,
    brandPillY,
    brandPillW,
    layout.brandPillHeight,
    layout.brandPillHeight / 2
  );
  ctx.fillStyle = "rgba(9, 11, 16, 0.72)";
  ctx.fill();
  ctx.strokeStyle = "rgba(255, 255, 255, 0.16)";
  ctx.lineWidth = Math.max(1, layout.shortEdge * 0.0014);
  ctx.stroke();

  drawRtMagaBrandMark(
    ctx,
    brandPillX + layout.brandPadX,
    brandPillY + layout.brandPadY,
    layout.brandIconSize,
    palette.accentStart
  );

  ctx.fillStyle = "#f8fafc";
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.fillText(
    brandWordmark,
    brandPillX + layout.brandPadX + layout.brandIconSize + layout.brandGap,
    brandPillY + layout.brandPillHeight / 2 + layout.brandFontSize * 0.03
  );
  ctx.restore();

  // 5. Crisp Card Rim Border
  ctx.save();
  const rimInset = Math.max(0.75, layout.shortEdge * 0.0012);
  traceRoundedRect(
    ctx,
    rimInset,
    rimInset,
    cardRect.width - rimInset * 2,
    cardRect.height - rimInset * 2,
    Math.max(0, cardRect.radius - rimInset)
  );
  ctx.strokeStyle = shadow.enabled
    ? "rgba(255, 255, 255, 0.14)"
    : "rgba(255, 255, 255, 0.11)";
  ctx.lineWidth = Math.max(1, layout.shortEdge * 0.0018);
  ctx.stroke();
  ctx.restore();

  ctx.restore();
}
