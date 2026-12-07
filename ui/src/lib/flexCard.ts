import type { Language } from "./types";

export type FlexCardAspectRatio = "4:3" | "3:4" | "1:1" | "16:9" | "9:16" | "2:3" | "3:2";
export type FlexCardVariantGroup = "4:3" | "1:1" | "16:9" | "2:3";
export type FlexCardLayoutDirection = "row" | "column";
export type FlexCardCoverPlacement = "start" | "end";
export type FlexCardStaticPreset = "720p" | "1080p" | "2K" | "4K";
export type FlexCardInfoBgMode = "blur" | "color";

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

/** 90% blur intensity ratio applied to the share card / cover-derived text backdrop. */
export const FLEX_CARD_BLUR_PERCENT = 90;
export const FLEX_CARD_BLUR_RATIO = 0.09;

/** Curated color palette for custom text-area background styling. */
export const FLEX_CARD_COLOR_PALETTE: readonly string[] = [
  "#0f1119",
  "#181825",
  "#1e1b2e",
  "#241527",
  "#2a141c",
  "#132229",
  "#12241d",
  "#261d14",
  "#1f2937",
  "#f1f5f9",
];

export const FLEX_COMMENT_MAX_CHARS = 80;
export const FLEX_REVIEWER_NAME_MAX_CHARS = 15;
export const FLEX_TAGS_MAX_LINES = 3;

export interface FlexCardRatioConfig {
  aspectRatio: FlexCardAspectRatio;
  group: FlexCardVariantGroup;
  direction: FlexCardLayoutDirection;
  ratioW: number;
  ratioH: number;
  /** Fraction of card primary axis occupied by the sharp cover layer (including soft feather). */
  coverBleedPct: number;
  /** Fraction of card primary axis where the info content zone begins. */
  infoStartPct: number;
  /** Four normalized scrim gradient stops (transparent -> soft -> dense -> solid surface). */
  scrimStops: readonly [number, number, number, number];
  maxTagLines: number;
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
 * Unified configuration map across all 7 aspect ratios:
 * - Landscape (`4:3`, `3:2`, `16:9`) -> horizontal (`row`): Cover LEFT, info RIGHT
 * - Portrait & square (`3:4`, `2:3`, `1:1`, `9:16`) -> vertical (`column`): Cover TOP, info BELOW
 */
export const FLEX_CARD_RATIO_CONFIGS: Readonly<Record<FlexCardAspectRatio, FlexCardRatioConfig>> =
  Object.freeze({
    "4:3": {
      aspectRatio: "4:3",
      group: "4:3",
      direction: "row",
      ratioW: 4,
      ratioH: 3,
      coverBleedPct: 0.58,
      infoStartPct: 0.48,
      scrimStops: [0.34, 0.42, 0.50, 0.58],
      maxTagLines: FLEX_TAGS_MAX_LINES,
      maxCommentLines: 2,
      titleScale: 0.054,
      progressFontScale: 0.031,
      tagFontScale: 0.026,
      commentFontScale: 0.028,
      padScale: 0.042,
      previewMaxWidth: 400,
      previewMaxHeight: 300,
    },
    "3:4": {
      aspectRatio: "3:4",
      group: "4:3",
      direction: "column",
      ratioW: 3,
      ratioH: 4,
      coverBleedPct: 0.58,
      infoStartPct: 0.46,
      scrimStops: [0.30, 0.39, 0.48, 0.57],
      maxTagLines: FLEX_TAGS_MAX_LINES,
      maxCommentLines: 2,
      titleScale: 0.054,
      progressFontScale: 0.031,
      tagFontScale: 0.026,
      commentFontScale: 0.028,
      padScale: 0.044,
      previewMaxWidth: 300,
      previewMaxHeight: 400,
    },
    "1:1": {
      aspectRatio: "1:1",
      group: "1:1",
      direction: "column",
      ratioW: 1,
      ratioH: 1,
      coverBleedPct: 0.56,
      infoStartPct: 0.43,
      scrimStops: [0.26, 0.35, 0.44, 0.55],
      maxTagLines: FLEX_TAGS_MAX_LINES,
      maxCommentLines: 2,
      titleScale: 0.050,
      progressFontScale: 0.029,
      tagFontScale: 0.024,
      commentFontScale: 0.026,
      padScale: 0.040,
      previewMaxWidth: 340,
      previewMaxHeight: 340,
    },
    "16:9": {
      aspectRatio: "16:9",
      group: "16:9",
      direction: "row",
      ratioW: 16,
      ratioH: 9,
      coverBleedPct: 0.56,
      infoStartPct: 0.46,
      scrimStops: [0.32, 0.40, 0.48, 0.56],
      maxTagLines: FLEX_TAGS_MAX_LINES,
      maxCommentLines: 2,
      titleScale: 0.056,
      progressFontScale: 0.031,
      tagFontScale: 0.026,
      commentFontScale: 0.028,
      padScale: 0.044,
      previewMaxWidth: 420,
      previewMaxHeight: 236,
    },
    "9:16": {
      aspectRatio: "9:16",
      group: "16:9",
      direction: "column",
      ratioW: 9,
      ratioH: 16,
      coverBleedPct: 0.60,
      infoStartPct: 0.50,
      scrimStops: [0.34, 0.43, 0.52, 0.60],
      maxTagLines: FLEX_TAGS_MAX_LINES,
      maxCommentLines: 3,
      titleScale: 0.058,
      progressFontScale: 0.032,
      tagFontScale: 0.027,
      commentFontScale: 0.029,
      padScale: 0.046,
      previewMaxWidth: 248,
      previewMaxHeight: 440,
    },
    "2:3": {
      aspectRatio: "2:3",
      group: "2:3",
      direction: "column",
      ratioW: 2,
      ratioH: 3,
      coverBleedPct: 0.58,
      infoStartPct: 0.47,
      scrimStops: [0.32, 0.40, 0.49, 0.58],
      maxTagLines: FLEX_TAGS_MAX_LINES,
      maxCommentLines: 3,
      titleScale: 0.056,
      progressFontScale: 0.031,
      tagFontScale: 0.026,
      commentFontScale: 0.028,
      padScale: 0.044,
      previewMaxWidth: 272,
      previewMaxHeight: 408,
    },
    "3:2": {
      aspectRatio: "3:2",
      group: "2:3",
      direction: "row",
      ratioW: 3,
      ratioH: 2,
      coverBleedPct: 0.57,
      infoStartPct: 0.47,
      scrimStops: [0.33, 0.41, 0.49, 0.57],
      maxTagLines: FLEX_TAGS_MAX_LINES,
      maxCommentLines: 2,
      titleScale: 0.055,
      progressFontScale: 0.031,
      tagFontScale: 0.026,
      commentFontScale: 0.028,
      padScale: 0.042,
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
  /** Base card surface hex (dark obsidian for blur mode; chosen custom hex for color mode). */
  surfaceHex: string;
  /** Comma-separated RGB triplet for `rgba(r, g, b, a)` scrim stops. */
  surfaceRgb: string;
  /** Subtle ambient glow RGB triplet derived from cover artwork or chosen color for Shadow ON. */
  glowRgb: string;
  /** Progress bar gradient start color. */
  accentStart: string;
  /** Progress bar gradient end color. */
  accentEnd: string;
}

export interface FlexCardInkTheme {
  isLightSurface: boolean;
  textPrimary: string;
  textSecondary: string;
  trackBg: string;
  tagBg: string;
  tagBorder: string;
  tagText: string;
  tagOverflowBg: string;
  tagOverflowBorder: string;
  tagOverflowText: string;
  reviewBg: string;
  reviewBorder: string;
  avatarRing: string;
  avatarFallbackBgStart: string;
  avatarFallbackBgEnd: string;
  avatarFallbackFg: string;
  cardBorderShadowOn: string;
  cardBorderShadowOff: string;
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
  infoBgMode?: FlexCardInfoBgMode;
  infoBgColor?: string;
  selectedTags: string[];
  totalChapters: number;
  chaptersRead: number;
  personalNote: string;
  reviewerName?: string;
  showReviewerName?: boolean;
  coverTransform: FlexCardCoverTransform;
  coverPlacement?: FlexCardCoverPlacement;
  surfacePalette?: FlexCardSurfacePalette;
  accentHex?: string;
}

export interface FlexCardResolvedRenderState {
  aspectRatio: FlexCardAspectRatio;
  group: FlexCardVariantGroup;
  direction: FlexCardLayoutDirection;
  shadowEnabled: boolean;
  infoBgMode: FlexCardInfoBgMode;
  infoBgColor: string;
  ink: FlexCardInkTheme;
  title: string;
  selectedTags: string[];
  totalChapters: number;
  chaptersRead: number;
  readingPercent: number;
  personalNote: string;
  reviewerNameDisplayed: string;
  coverTransform: FlexCardCoverTransform;
  coverPlacement: FlexCardCoverPlacement;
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
  coverPlacement: FlexCardCoverPlacement;
  outerWidth: number;
  outerHeight: number;
  cardRect: FlexCardRect;
  shadow: FlexCardShadowMetrics;
  shortEdge: number;
  padX: number;
  padY: number;
  /** Full-bleed sharp cover rect relative to `cardRect` origin `(0, 0)`. */
  coverRect: FlexCardRect;
  /** Info panel rect relative to `cardRect` origin `(0, 0)`. */
  infoRect: FlexCardRect;
  /** 90% cover-blur radius in px proportional to card shortEdge. */
  infoBgBlurPx: number;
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
  tagGapX: number;
  tagGapY: number;
  maxTagLines: number;
  reviewerNameFontSize: number;
  reviewerNameLineHeight: number;
  reviewerNameGap: number;
  commentFontSize: number;
  commentLineHeight: number;
  maxCommentLines: number;
  avatarSize: number;
  reviewPadX: number;
  reviewPadY: number;
  reviewGap: number;
  reviewRadius: number;
  sectionGap: number;
  tagTopGap: number;
  scrimStops: readonly [number, number, number, number];
}

export interface FlexCardTagChipLayout {
  label: string;
  width: number;
  isOverflow: boolean;
}

export interface FlexCardTagLinesLayout {
  rows: FlexCardTagChipLayout[][];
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
  flexCardInfoBgLabel: string;
  flexCardInfoBgBlur: string;
  flexCardInfoBgColor: string;
  flexCardCustomColorLabel: string;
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
  flexCardReviewerNameToggle: string;
  flexCardReviewerNamePlaceholder: string;
  flexCardAvatarLabel: string;
  flexCardAvatarUploadBtn: string;
  flexCardAvatarClearBtn: string;
  flexCardResolutionLabel: string;
  flexCardSaveBtn: string;
  flexCardSaveImageBtn: string;
  flexCardCopyBtn: string;
  flexCardAddCommentHint: string;
  flexCardAddTagsHint: string;
  flexCardSwapCoverHint: string;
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
  flexCardInfoBgLabel: "Text Background",
  flexCardInfoBgBlur: "Blur",
  flexCardInfoBgColor: "Solid",
  flexCardCustomColorLabel: "Custom Color",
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
  flexCardReviewerNameToggle: "Display Name",
  flexCardReviewerNamePlaceholder: "Your name (max 15 chars)",
  flexCardAvatarLabel: "Reviewer Photo",
  flexCardAvatarUploadBtn: "Choose Photo",
  flexCardAvatarClearBtn: "Remove",
  flexCardResolutionLabel: "Quality",
  flexCardSaveBtn: "Save",
  flexCardSaveImageBtn: "Save Image",
  flexCardCopyBtn: "Copy to Clipboard",
  flexCardAddCommentHint: "Tap to add comment…",
  flexCardAddTagsHint: "Tap to edit tags",
  flexCardSwapCoverHint: "Release to swap side",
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
  flexCardInfoBgLabel: "Nền thông tin",
  flexCardInfoBgBlur: "Làm mờ",
  flexCardInfoBgColor: "Đơn sắc",
  flexCardCustomColorLabel: "Màu tùy chọn",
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
  flexCardReviewerNameToggle: "Hiển thị tên",
  flexCardReviewerNamePlaceholder: "Tên của bạn (tối đa 15 ký tự)",
  flexCardAvatarLabel: "Ảnh đại diện",
  flexCardAvatarUploadBtn: "Chọn ảnh",
  flexCardAvatarClearBtn: "Xóa ảnh",
  flexCardResolutionLabel: "Độ phân giải",
  flexCardSaveBtn: "Lưu",
  flexCardSaveImageBtn: "Lưu ảnh",
  flexCardCopyBtn: "Sao chép vào bộ nhớ tạm",
  flexCardAddCommentHint: "Chạm để thêm nhận xét…",
  flexCardAddTagsHint: "Chạm để chọn thẻ",
  flexCardSwapCoverHint: "Thả để đổi vị trí bìa",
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
  flexCardInfoBgLabel: "文字区背景",
  flexCardInfoBgBlur: "模糊",
  flexCardInfoBgColor: "纯色",
  flexCardCustomColorLabel: "自定义颜色",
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
  flexCardReviewerNameToggle: "显示署名",
  flexCardReviewerNamePlaceholder: "输入名称（最多 15 字）",
  flexCardAvatarLabel: "评论头像",
  flexCardAvatarUploadBtn: "选择头像",
  flexCardAvatarClearBtn: "移除",
  flexCardResolutionLabel: "清晰度",
  flexCardSaveBtn: "保存",
  flexCardSaveImageBtn: "保存图片",
  flexCardCopyBtn: "复制",
  flexCardAddCommentHint: "点击添加短评…",
  flexCardAddTagsHint: "点击编辑标签",
  flexCardSwapCoverHint: "松开以交换封面位置",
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
  flexCardInfoBgLabel: "テキスト背景",
  flexCardInfoBgBlur: "ぼかし",
  flexCardInfoBgColor: "単色",
  flexCardCustomColorLabel: "カスタム色",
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
  flexCardReviewerNameToggle: "名前を表示",
  flexCardReviewerNamePlaceholder: "名前を入力（最大15文字）",
  flexCardAvatarLabel: "アイコン画像",
  flexCardAvatarUploadBtn: "画像を選択",
  flexCardAvatarClearBtn: "削除",
  flexCardResolutionLabel: "解像度",
  flexCardSaveBtn: "保存",
  flexCardSaveImageBtn: "画像を保存",
  flexCardCopyBtn: "コピー",
  flexCardAddCommentHint: "タップして感想を追加…",
  flexCardAddTagsHint: "タップしてタグを編集",
  flexCardSwapCoverHint: "離して表紙の位置を入替",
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
  flexCardInfoBgLabel: "Фон текста",
  flexCardInfoBgBlur: "Размытие",
  flexCardInfoBgColor: "Сплошной",
  flexCardCustomColorLabel: "Свой цвет",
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
  flexCardReviewerNameToggle: "Показать имя",
  flexCardReviewerNamePlaceholder: "Ваше имя (до 15 симв.)",
  flexCardAvatarLabel: "Аватар",
  flexCardAvatarUploadBtn: "Выбрать фото",
  flexCardAvatarClearBtn: "Удалить",
  flexCardResolutionLabel: "Качество",
  flexCardSaveBtn: "Сохранить",
  flexCardSaveImageBtn: "Сохранить",
  flexCardCopyBtn: "Копировать",
  flexCardAddCommentHint: "Нажмите, чтобы добавить заметку…",
  flexCardAddTagsHint: "Нажмите для выбора тегов",
  flexCardSwapCoverHint: "Отпустите, чтобы поменять сторону",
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
  flexCardInfoBgLabel: "텍스트 배경",
  flexCardInfoBgBlur: "흐림",
  flexCardInfoBgColor: "단색",
  flexCardCustomColorLabel: "사용자 지정 색상",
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
  flexCardReviewerNameToggle: "이름 표시",
  flexCardReviewerNamePlaceholder: "이름 입력 (최대 15자)",
  flexCardAvatarLabel: "프로필 사진",
  flexCardAvatarUploadBtn: "사진 선택",
  flexCardAvatarClearBtn: "삭제",
  flexCardResolutionLabel: "해상도",
  flexCardSaveBtn: "저장",
  flexCardSaveImageBtn: "이미지 저장",
  flexCardCopyBtn: "복사",
  flexCardAddCommentHint: "탭하여 메모 추가…",
  flexCardAddTagsHint: "탭하여 태그 편집",
  flexCardSwapCoverHint: "놓아서 표지 위치 바꾸기",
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
  flexCardInfoBgLabel: "พื้นหลังข้อความ",
  flexCardInfoBgBlur: "เบลอ",
  flexCardInfoBgColor: "สีทึบ",
  flexCardCustomColorLabel: "สีที่กำหนดเอง",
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
  flexCardReviewerNameToggle: "แสดงชื่อ",
  flexCardReviewerNamePlaceholder: "ชื่อของคุณ (สูงสุด 15 ตัวอักษร)",
  flexCardAvatarLabel: "รูปโปรไฟล์",
  flexCardAvatarUploadBtn: "เลือกรูป",
  flexCardAvatarClearBtn: "ลบ",
  flexCardResolutionLabel: "ความละเอียด",
  flexCardSaveBtn: "บันทึก",
  flexCardSaveImageBtn: "บันทึกรูปภาพ",
  flexCardCopyBtn: "คัดลอก",
  flexCardAddCommentHint: "แตะเพื่อเพิ่มโน้ต…",
  flexCardAddTagsHint: "แตะเพื่อแก้ไขแท็ก",
  flexCardSwapCoverHint: "ปล่อยเพื่อสลับตำแหน่งปก",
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

export function normalizeHexColor(raw?: string | null, fallback = "#0f1119"): string {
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
  return fallback;
}

function parseHexChannels(hex: string, fallback = DEFAULT_FLEX_ACCENT): [number, number, number] {
  const norm = normalizeHexColor(hex, fallback);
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

function channelRelativeLuminance(c: number): number {
  const s = clampNumber(c, 0, 255) / 255;
  return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
}

/**
 * Computes WCAG-safe typography & pill tokens for the text area surface.
 * Blur mode always runs over a dark readability veil; custom Color mode adapts cleanly to
 * light or dark palette selections.
 */
export function computeFlexInfoInkTheme(
  mode: FlexCardInfoBgMode,
  surfaceHex: string
): FlexCardInkTheme {
  let isLightSurface = false;
  if (mode === "color") {
    const [r, g, b] = parseHexChannels(surfaceHex, "#0f1119");
    const lum =
      0.2126 * channelRelativeLuminance(r) +
      0.7152 * channelRelativeLuminance(g) +
      0.0722 * channelRelativeLuminance(b);
    const contrastDark = (lum + 0.05) / (0.008 + 0.05);
    const contrastLight = (0.955 + 0.05) / (lum + 0.05);
    isLightSurface = contrastDark > contrastLight;
  }

  if (isLightSurface) {
    return {
      isLightSurface: true,
      textPrimary: "#0f172a",
      textSecondary: "rgba(15, 23, 42, 0.82)",
      trackBg: "rgba(15, 23, 42, 0.16)",
      tagBg: "rgba(15, 23, 42, 0.085)",
      tagBorder: "rgba(15, 23, 42, 0.16)",
      tagText: "rgba(15, 23, 42, 0.88)",
      tagOverflowBg: "rgba(15, 23, 42, 0.15)",
      tagOverflowBorder: "rgba(15, 23, 42, 0.26)",
      tagOverflowText: "#0f172a",
      reviewBg: "rgba(15, 23, 42, 0.08)",
      reviewBorder: "rgba(15, 23, 42, 0.14)",
      avatarRing: "rgba(15, 23, 42, 0.22)",
      avatarFallbackBgStart: "rgba(15, 23, 42, 0.16)",
      avatarFallbackBgEnd: "rgba(15, 23, 42, 0.06)",
      avatarFallbackFg: "rgba(15, 23, 42, 0.72)",
      cardBorderShadowOn: "rgba(15, 23, 42, 0.16)",
      cardBorderShadowOff: "rgba(15, 23, 42, 0.12)",
    };
  }

  return {
    isLightSurface: false,
    textPrimary: "#f8fafc",
    textSecondary: "rgba(248, 250, 252, 0.88)",
    trackBg: "rgba(255, 255, 255, 0.15)",
    tagBg: "rgba(255, 255, 255, 0.095)",
    tagBorder: "rgba(255, 255, 255, 0.16)",
    tagText: "rgba(248, 250, 252, 0.9)",
    tagOverflowBg: "rgba(255, 255, 255, 0.17)",
    tagOverflowBorder: "rgba(255, 255, 255, 0.26)",
    tagOverflowText: "#f8fafc",
    reviewBg: "rgba(7, 9, 15, 0.56)",
    reviewBorder: "rgba(255, 255, 255, 0.13)",
    avatarRing: "rgba(255, 255, 255, 0.22)",
    avatarFallbackBgStart: "rgba(255, 255, 255, 0.15)",
    avatarFallbackBgEnd: "rgba(255, 255, 255, 0.05)",
    avatarFallbackFg: "rgba(248, 250, 252, 0.78)",
    cardBorderShadowOn: "rgba(255, 255, 255, 0.14)",
    cardBorderShadowOff: "rgba(255, 255, 255, 0.11)",
  };
}

/**
 * Derives a cohesive progress-bar accent gradient (`accentStart -> accentEnd`) from the active
 * app accent color.
 */
export function buildAccentGradient(accentHex?: string | null): {
  accentStart: string;
  accentEnd: string;
} {
  const accentStart = normalizeHexColor(accentHex, DEFAULT_FLEX_ACCENT);
  const [r, g, b] = parseHexChannels(accentStart);
  const accentEnd = channelsToHex(
    r + (255 - r) * 0.36,
    g + (255 - g) * 0.44,
    b + (255 - b) * 0.16
  );
  return { accentStart, accentEnd };
}

/**
 * Extracts a cohesive dark obsidian card surface & subtle ambient glow RGB from cover RGBA pixels.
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

  const sr = Math.round(clampNumber(14 * 0.87 + domR * 0.13, 10, 34));
  const sg = Math.round(clampNumber(16 * 0.87 + domG * 0.13, 11, 36));
  const sb = Math.round(clampNumber(23 * 0.87 + domB * 0.13, 15, 44));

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

/**
 * Sanitizes and strictly clamps the optional reviewer display name to 15 graphemes.
 */
export function sanitizeReviewerName(raw?: string | null): string {
  const collapsed = (raw ?? "").normalize("NFC").replace(/\s+/g, " ").trim();
  if (!collapsed) return "";
  return splitGraphemes(collapsed).slice(0, FLEX_REVIEWER_NAME_MAX_CHARS).join("").trimEnd();
}

/**
 * Sanitizes and strictly clamps the personal review note to 80 graphemes.
 */
export function sanitizePersonalNote(raw?: string | null): string {
  const trimmed = (raw ?? "").normalize("NFC").trim();
  if (!trimmed) return "";
  return splitGraphemes(trimmed).slice(0, FLEX_COMMENT_MAX_CHARS).join("").trimEnd();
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
  maxContainerHeight = 420
): { width: number; height: number } {
  const cfg = FLEX_CARD_RATIO_CONFIGS[aspectRatio];
  const capW = Math.min(cfg.previewMaxWidth, Math.max(180, maxContainerWidth));
  const capH = Math.min(cfg.previewMaxHeight, Math.max(150, maxContainerHeight));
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

  const infoBgMode: FlexCardInfoBgMode = state.infoBgMode === "color" ? "color" : "blur";
  const basePalette = state.surfacePalette ?? DEFAULT_FLEX_SURFACE_PALETTE;
  const infoBgColor = normalizeHexColor(state.infoBgColor, basePalette.surfaceHex);
  const { accentStart, accentEnd } = buildAccentGradient(
    state.accentHex ?? basePalette.accentStart
  );

  let surfaceHex = basePalette.surfaceHex;
  let surfaceRgb = basePalette.surfaceRgb;
  let glowRgb = basePalette.glowRgb;
  if (infoBgMode === "color") {
    const [r, g, b] = parseHexChannels(infoBgColor, "#0f1119");
    surfaceHex = infoBgColor;
    surfaceRgb = `${r}, ${g}, ${b}`;
    glowRgb = `${Math.round(clampNumber(r * 0.65 + 70 * 0.35, 42, 224))}, ${Math.round(clampNumber(g * 0.65 + 78 * 0.35, 42, 224))}, ${Math.round(clampNumber(b * 0.65 + 98 * 0.35, 48, 232))}`;
  }

  const ink = computeFlexInfoInkTheme(infoBgMode, surfaceHex);
  const personalNote = sanitizePersonalNote(state.personalNote);
  const cleanName = sanitizeReviewerName(state.reviewerName);
  const reviewerNameDisplayed =
    personalNote.length > 0 && state.showReviewerName !== false && cleanName.length > 0
      ? cleanName
      : "";

  const coverPlacement: FlexCardCoverPlacement = state.coverPlacement === "end" ? "end" : "start";

  return {
    aspectRatio: state.aspectRatio,
    group: cfg.group,
    direction: cfg.direction,
    shadowEnabled: Boolean(state.shadowEnabled),
    infoBgMode,
    infoBgColor,
    ink,
    title,
    selectedTags: cleanTags,
    totalChapters: Math.max(
      0,
      Math.floor(Number.isFinite(state.totalChapters) ? state.totalChapters : 0)
    ),
    chaptersRead: Math.max(
      0,
      Math.floor(Number.isFinite(state.chaptersRead) ? state.chaptersRead : 0)
    ),
    readingPercent: computeReadingPercent(state.chaptersRead, state.totalChapters),
    personalNote,
    reviewerNameDisplayed,
    coverTransform,
    coverPlacement,
    surfacePalette: {
      surfaceHex,
      surfaceRgb,
      glowRgb,
      accentStart,
      accentEnd,
    },
  };
}

/**
 * Single source of truth layout engine shared verbatim by `FlexCard.svelte` (DOM) and
 * `renderFlexCardToContext()` (Canvas2D / OffscreenCanvas export).
 */
export function computeFlexCardLayout(
  outerWidth: number,
  outerHeight: number,
  aspectRatio: FlexCardAspectRatio,
  shadowEnabled: boolean,
  coverPlacement: FlexCardCoverPlacement = "start"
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
  const infoBgBlurPx = Math.max(14, Math.round(shortEdge * FLEX_CARD_BLUR_RATIO));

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

  let coverRect: FlexCardRect;
  let infoRect: FlexCardRect;
  let infoContentTopPad: number;
  let infoContentBottomPad: number;
  let infoContentPadX: number;

  if (cfg.direction === "row") {
    const coverW = Math.round(cardW * cfg.coverBleedPct);
    const infoStart = Math.round(cardW * cfg.infoStartPct);
    infoContentPadX = Math.round(padX * 0.92);
    if (coverPlacement === "end") {
      coverRect = { x: cardW - coverW, y: 0, width: coverW, height: cardH, radius: 0 };
      infoRect = { x: 0, y: 0, width: cardW - infoStart, height: cardH, radius: 0 };
      infoContentTopPad = padY;
      infoContentBottomPad = padY;
    } else {
      coverRect = { x: 0, y: 0, width: coverW, height: cardH, radius: 0 };
      infoRect = { x: infoStart, y: 0, width: cardW - infoStart, height: cardH, radius: 0 };
      infoContentTopPad = Math.round(brandInsetTop + brandPillHeight + shortEdge * 0.028);
      infoContentBottomPad = padY;
    }
  } else {
    const coverH = Math.round(cardH * cfg.coverBleedPct);
    const infoStart = Math.round(cardH * cfg.infoStartPct);
    infoContentPadX = padX;
    if (coverPlacement === "end") {
      coverRect = { x: 0, y: cardH - coverH, width: cardW, height: coverH, radius: 0 };
      infoRect = { x: 0, y: 0, width: cardW, height: cardH - infoStart, radius: 0 };
      infoContentTopPad = Math.round(brandInsetTop + brandPillHeight + shortEdge * 0.024);
      infoContentBottomPad = Math.round(padY * (aspectRatio === "1:1" ? 0.85 : 1));
    } else {
      coverRect = { x: 0, y: 0, width: cardW, height: coverH, radius: 0 };
      infoRect = { x: 0, y: infoStart, width: cardW, height: cardH - infoStart, radius: 0 };
      infoContentTopPad = Math.round(shortEdge * (aspectRatio === "1:1" ? 0.018 : 0.024));
      infoContentBottomPad = Math.round(padY * (aspectRatio === "1:1" ? 0.85 : 1));
    }
  }

  const infoContentWidth = Math.max(48, infoRect.width - infoContentPadX * 2);

  // Vietnamese diacritic-safe typography metrics
  const titleFontSize = shortEdge * cfg.titleScale;
  const titleLineHeight = titleFontSize * 1.28;
  const titlePadBlock = titleFontSize * 0.08;

  const progressFontSize = shortEdge * cfg.progressFontScale;
  const progressIconSize = progressFontSize * 1.18;
  const progressBarHeight = Math.max(4, shortEdge * 0.016);
  const progressRowGap = shortEdge * 0.020;

  const tagFontSize = shortEdge * cfg.tagFontScale;
  const tagPadX = tagFontSize * 0.68;
  const tagHeight = tagFontSize * 1.78;
  const tagGapX = tagFontSize * 0.38;
  const tagGapY = tagFontSize * 0.36;

  const commentFontSize = shortEdge * cfg.commentFontScale;
  const commentLineHeight = commentFontSize * 1.32;
  const reviewerNameFontSize = commentFontSize * 1.04;
  const reviewerNameLineHeight = reviewerNameFontSize * 1.24;
  const reviewerNameGap = Math.max(1, commentFontSize * 0.16);
  const avatarSize = Math.round(shortEdge * 0.066);
  const reviewPadX = Math.round(shortEdge * 0.026);
  const reviewPadY = Math.round(shortEdge * 0.020);
  const reviewGap = Math.round(shortEdge * 0.022);
  const reviewRadius = Math.round(shortEdge * 0.026);
  const sectionGap = Math.round(shortEdge * (aspectRatio === "1:1" ? 0.016 : 0.020));
  const tagTopGap = Math.round(sectionGap + shortEdge * 0.012);

  return {
    aspectRatio,
    group: cfg.group,
    direction: cfg.direction,
    coverPlacement,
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
    infoBgBlurPx,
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
    tagGapX,
    tagGapY,
    maxTagLines: cfg.maxTagLines,
    reviewerNameFontSize,
    reviewerNameLineHeight,
    reviewerNameGap,
    commentFontSize,
    commentLineHeight,
    maxCommentLines: cfg.maxCommentLines,
    avatarSize,
    reviewPadX,
    reviewPadY,
    reviewGap,
    reviewRadius,
    sectionGap,
    tagTopGap,
    scrimStops: cfg.scrimStops,
  };
}

/**
 * Builds the exact CSS `linear-gradient(...)` string for the cover-to-info scrim.
 * - `color` mode: blends smoothly from transparent into the solid chosen palette color.
 * - `blur` mode: adds a soft dark readability veil over the 90%-blurred cover zone.
 */
export function buildFlexCardScrimCss(
  layout: FlexCardLayoutMetrics,
  palette: FlexCardSurfacePalette,
  infoBgMode: FlexCardInfoBgMode = "blur"
): string {
  const [s0, s1, s2, s3] = layout.scrimStops;
  const dir =
    layout.direction === "row"
      ? layout.coverPlacement === "end"
        ? "270deg"
        : "90deg"
      : layout.coverPlacement === "end"
        ? "0deg"
        : "180deg";
  const p = (v: number) => `${(v * 100).toFixed(1)}%`;

  if (infoBgMode === "blur") {
    const rgb = palette.surfaceRgb;
    return `linear-gradient(${dir}, rgba(${rgb}, 0) 0%, rgba(${rgb}, 0) ${p(s0)}, rgba(${rgb}, 0.24) ${p(s1)}, rgba(${rgb}, 0.56) ${p(s2)}, rgba(${rgb}, 0.68) ${p(s3)}, rgba(${rgb}, 0.74) 100%)`;
  }

  const rgb = palette.surfaceRgb;
  return `linear-gradient(${dir}, rgba(${rgb}, 0) 0%, rgba(${rgb}, 0) ${p(s0)}, rgba(${rgb}, 0.28) ${p(s1)}, rgba(${rgb}, 0.74) ${p(s2)}, rgba(${rgb}, 0.96) ${p(s3)}, rgb(${rgb}) 100%)`;
}

/**
 * Builds the CSS mask gradient that softly feathers the sharp cover art into the 90%-blurred
 * cover backdrop in `blur` mode (matching the Canvas2D feathered cover mask 1:1).
 */
export function buildFlexCoverFeatherMaskCss(layout: FlexCardLayoutMetrics): string {
  const dir =
    layout.direction === "row"
      ? layout.coverPlacement === "end"
        ? "270deg"
        : "90deg"
      : layout.coverPlacement === "end"
        ? "0deg"
        : "180deg";
  return `linear-gradient(${dir}, #000 0%, #000 66%, rgba(0, 0, 0, 0.58) 84%, transparent 100%)`;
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
// Grapheme-Safe Text Measurement, Wrapping & 3-Line Tag Packer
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
  while (
    graphemes.length > 0 &&
    measureWidth(`${graphemes.join("").trimEnd()}${ellipsis}`) > maxWidth
  ) {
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
 * Deterministic multi-line tag packer shared by `FlexCard.svelte` (DOM) and Canvas2D export.
 * Wraps overflowing tags cleanly across up to `maxLines` (max 3 lines), collapsing excess tags
 * into a single `+{N}` chip on the final visible line with zero mid-chip clipping.
 */
export function computeTagLinesLayout(
  tags: readonly string[],
  maxRowWidth: number,
  pillPadX: number,
  gapX: number,
  maxLines: number,
  measureWidth: (s: string) => number
): FlexCardTagLinesLayout {
  const cleanTags = tags.map((t) => t.trim()).filter((t) => t.length > 0);
  const clampedLines = Math.max(0, Math.min(FLEX_TAGS_MAX_LINES, Math.floor(maxLines)));
  if (cleanTags.length === 0 || maxRowWidth <= 0 || clampedLines <= 0) {
    return { rows: [], chips: [], visibleTags: [], overflowCount: 0 };
  }

  const total = cleanTags.length;
  const measureChip = (label: string) => Math.ceil(measureWidth(label) + pillPadX * 2);
  const measureOverflow = (remaining: number) => measureChip(`+${remaining}`);

  const rows: FlexCardTagChipLayout[][] = [];
  const visibleTags: string[] = [];
  let currentRow: FlexCardTagChipLayout[] = [];
  let usedW = 0;

  for (let i = 0; i < total; i += 1) {
    const tag = cleanTags[i];
    const isLastLine = rows.length === clampedLines - 1;
    const remainingAfter = total - (i + 1);
    const trailingReserve = isLastLine && remainingAfter > 0 ? gapX + measureOverflow(remainingAfter) : 0;
    const rawW = measureChip(tag);

    if (currentRow.length === 0) {
      const availFirst = Math.max(pillPadX * 2 + 12, maxRowWidth - trailingReserve);
      if (rawW <= availFirst) {
        currentRow.push({ label: tag, width: rawW, isOverflow: false });
        visibleTags.push(tag);
        usedW = rawW;
      } else {
        const innerMax = Math.max(8, availFirst - pillPadX * 2);
        const truncated = truncateTextToWidth(tag, innerMax, measureWidth);
        const truncW = Math.min(availFirst, measureChip(truncated));
        currentRow.push({ label: truncated, width: truncW, isOverflow: false });
        visibleTags.push(truncated);
        usedW = truncW;
        if (isLastLine && remainingAfter > 0) {
          break;
        }
      }
      continue;
    }

    if (usedW + gapX + rawW + trailingReserve <= maxRowWidth) {
      currentRow.push({ label: tag, width: rawW, isOverflow: false });
      visibleTags.push(tag);
      usedW += gapX + rawW;
      continue;
    }

    if (!isLastLine) {
      rows.push(currentRow);
      currentRow = [];
      usedW = 0;
      i -= 1;
      continue;
    }

    // Final line full -> stop packing and append +N chip below.
    break;
  }

  if (currentRow.length > 0) {
    rows.push(currentRow);
  }

  const overflowCount = Math.max(0, total - visibleTags.length);
  if (overflowCount > 0 && rows.length > 0) {
    const overflowLabel = `+${overflowCount}`;
    const lastRow = rows[rows.length - 1];
    lastRow.push({
      label: overflowLabel,
      width: measureChip(overflowLabel),
      isOverflow: true,
    });
  }

  const chips = rows.flat();
  return { rows, chips, visibleTags, overflowCount };
}

/**
 * Cached offscreen Canvas2D text measurer so DOM (`FlexCard.svelte`) matches Canvas2D export 1:1.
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

function createScratchCanvas(
  w: number,
  h: number
): { canvas: OffscreenCanvas | HTMLCanvasElement; ctx: FlexCanvasContext } | null {
  try {
    if (typeof OffscreenCanvas !== "undefined") {
      const canvas = new OffscreenCanvas(w, h);
      const ctx = canvas.getContext("2d");
      if (ctx) return { canvas, ctx };
    }
    if (typeof document !== "undefined") {
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (ctx) return { canvas, ctx };
    }
  } catch {
    // Fall back gracefully when running in headless Node tests.
  }
  return null;
}

function disposeScratchCanvas(canvas: OffscreenCanvas | HTMLCanvasElement | null): void {
  if (!canvas) return;
  canvas.width = 0;
  canvas.height = 0;
}

/**
 * Renders a fast, artifact-free 90% Gaussian-like blur of the cover art across the full card
 * surface by downscaling to 48x48, applying a 3-pass separable box blur, and upscaling with high
 * smoothing quality. Works identically across WebView2, Android WebView, and OffscreenCanvas 4K.
 */
function drawBlurredCoverBackdrop(
  ctx: FlexCanvasContext,
  coverImage: FlexImageDrawable,
  cardW: number,
  cardH: number,
  coverTransform: FlexCardCoverTransform
): void {
  if (!coverImage) return;
  const srcW = "naturalWidth" in coverImage ? coverImage.naturalWidth : coverImage.width;
  const srcH = "naturalHeight" in coverImage ? coverImage.naturalHeight : coverImage.height;
  const crop = computeCoverCropRect(srcW, srcH, cardW, cardH, {
    zoom: clampNumber(coverTransform.zoom * 1.12, 1, 2.5),
    panX: coverTransform.panX,
    panY: coverTransform.panY,
  });

  const tinySize = 48;
  const scratch = createScratchCanvas(tinySize, tinySize);
  if (scratch) {
    try {
      const sctx = scratch.ctx;
      sctx.imageSmoothingEnabled = true;
      sctx.imageSmoothingQuality = "high";
      sctx.drawImage(coverImage, crop.sx, crop.sy, crop.sw, crop.sh, 0, 0, tinySize, tinySize);

      // 3-pass separable 5-tap box blur approximates a heavy 90% Gaussian wash cleanly.
      const imgData = sctx.getImageData(0, 0, tinySize, tinySize);
      const src = imgData.data;
      const tmp = new Uint8ClampedArray(src.length);
      const radius = 3;
      const kernelLen = radius * 2 + 1;

      for (let pass = 0; pass < 3; pass += 1) {
        // Horizontal pass
        for (let y = 0; y < tinySize; y += 1) {
          for (let x = 0; x < tinySize; x += 1) {
            let r = 0;
            let g = 0;
            let b = 0;
            for (let k = -radius; k <= radius; k += 1) {
              const sx = Math.max(0, Math.min(tinySize - 1, x + k));
              const off = (y * tinySize + sx) * 4;
              r += src[off];
              g += src[off + 1];
              b += src[off + 2];
            }
            const dstOff = (y * tinySize + x) * 4;
            tmp[dstOff] = Math.round(r / kernelLen);
            tmp[dstOff + 1] = Math.round(g / kernelLen);
            tmp[dstOff + 2] = Math.round(b / kernelLen);
            tmp[dstOff + 3] = 255;
          }
        }
        // Vertical pass
        for (let y = 0; y < tinySize; y += 1) {
          for (let x = 0; x < tinySize; x += 1) {
            let r = 0;
            let g = 0;
            let b = 0;
            for (let k = -radius; k <= radius; k += 1) {
              const sy = Math.max(0, Math.min(tinySize - 1, y + k));
              const off = (sy * tinySize + x) * 4;
              r += tmp[off];
              g += tmp[off + 1];
              b += tmp[off + 2];
            }
            const dstOff = (y * tinySize + x) * 4;
            src[dstOff] = Math.round(r / kernelLen);
            src[dstOff + 1] = Math.round(g / kernelLen);
            src[dstOff + 2] = Math.round(b / kernelLen);
            src[dstOff + 3] = 255;
          }
        }
      }
      sctx.putImageData(imgData, 0, 0);

      ctx.save();
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(scratch.canvas, 0, 0, tinySize, tinySize, 0, 0, cardW, cardH);
      ctx.restore();
      return;
    } finally {
      disposeScratchCanvas(scratch.canvas);
    }
  }

  // Fallback path (headless mock Canvas in Node tests)
  ctx.save();
  ctx.drawImage(coverImage, crop.sx, crop.sy, crop.sw, crop.sh, 0, 0, cardW, cardH);
  ctx.restore();
}

/**
 * Draws the high-resolution cover inside `coverRect`, softly feathering its trailing edge into
 * the 90%-blurred backdrop when `infoBgMode === "blur"`.
 */
function drawSharpCoverLayer(
  ctx: FlexCanvasContext,
  coverImage: FlexImageDrawable,
  layout: FlexCardLayoutMetrics,
  resolved: FlexCardResolvedRenderState
): void {
  const { coverRect } = layout;
  const palette = resolved.surfacePalette;

  if (!coverImage) {
    ctx.save();
    ctx.beginPath();
    ctx.rect(coverRect.x, coverRect.y, coverRect.width, coverRect.height);
    ctx.clip();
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

    const wmSize = Math.min(coverRect.width, coverRect.height) * 0.24;
    ctx.globalAlpha = 0.22;
    drawRtMagaBrandMark(
      ctx,
      coverRect.x + (coverRect.width - wmSize) / 2,
      coverRect.y + (coverRect.height - wmSize) / 2,
      wmSize,
      palette.accentStart
    );
    ctx.restore();
    return;
  }

  const srcW = "naturalWidth" in coverImage ? coverImage.naturalWidth : coverImage.width;
  const srcH = "naturalHeight" in coverImage ? coverImage.naturalHeight : coverImage.height;
  const crop = computeCoverCropRect(
    srcW,
    srcH,
    coverRect.width,
    coverRect.height,
    resolved.coverTransform
  );

  // In blur mode, feather the sharp cover edge via an offscreen destination-in alpha mask so it
  // melts seamlessly into the 90%-blurred cover art behind the text.
  if (resolved.infoBgMode === "blur") {
    const scratch = createScratchCanvas(
      Math.max(1, Math.round(coverRect.width)),
      Math.max(1, Math.round(coverRect.height))
    );
    if (scratch) {
      try {
        const sctx = scratch.ctx;
        const sw = scratch.canvas.width;
        const sh = scratch.canvas.height;
        sctx.imageSmoothingEnabled = true;
        sctx.imageSmoothingQuality = "high";
        sctx.drawImage(coverImage, crop.sx, crop.sy, crop.sw, crop.sh, 0, 0, sw, sh);

        sctx.globalCompositeOperation = "destination-in";
        const maskGrad =
          layout.direction === "row"
            ? layout.coverPlacement === "end"
              ? sctx.createLinearGradient(sw, 0, 0, 0)
              : sctx.createLinearGradient(0, 0, sw, 0)
            : layout.coverPlacement === "end"
              ? sctx.createLinearGradient(0, sh, 0, 0)
              : sctx.createLinearGradient(0, 0, 0, sh);
        maskGrad.addColorStop(0, "rgba(0, 0, 0, 1)");
        maskGrad.addColorStop(0.66, "rgba(0, 0, 0, 1)");
        maskGrad.addColorStop(0.84, "rgba(0, 0, 0, 0.58)");
        maskGrad.addColorStop(1, "rgba(0, 0, 0, 0)");
        sctx.fillStyle = maskGrad;
        sctx.fillRect(0, 0, sw, sh);

        ctx.save();
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(scratch.canvas, coverRect.x, coverRect.y, coverRect.width, coverRect.height);
        ctx.restore();
        return;
      } finally {
        disposeScratchCanvas(scratch.canvas);
      }
    }
  }

  ctx.save();
  ctx.beginPath();
  ctx.rect(coverRect.x, coverRect.y, coverRect.width, coverRect.height);
  ctx.clip();
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = "high";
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
  ctx.restore();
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

  traceRoundedRect(ctx, 3, 3, 94, 94, 24);
  ctx.fillStyle = "#181a24";
  ctx.fill();

  traceRoundedRect(ctx, 4.25, 4.25, 91.5, 91.5, 22.75);
  ctx.strokeStyle = "rgba(255, 255, 255, 0.18)";
  ctx.lineWidth = 2;
  ctx.stroke();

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

  ctx.beginPath();
  ctx.moveTo(12, 7);
  ctx.lineTo(12, 21);
  ctx.stroke();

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

function drawCircularAvatar(
  ctx: FlexCanvasContext,
  cx: number,
  cy: number,
  diameter: number,
  avatarImage: FlexImageDrawable,
  ink: FlexCardInkTheme,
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
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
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
    bgGrad.addColorStop(0, ink.avatarFallbackBgStart);
    bgGrad.addColorStop(1, ink.avatarFallbackBgEnd);
    ctx.fillStyle = bgGrad;
    ctx.fillRect(cx - radius, cy - radius, diameter, diameter);

    ctx.fillStyle = ink.avatarFallbackFg;
    ctx.beginPath();
    ctx.arc(cx, cy - radius * 0.18, radius * 0.30, 0, Math.PI * 2);
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy + radius * 0.74, radius * 0.56, Math.PI * 1.12, Math.PI * 1.88);
    ctx.closePath();
    ctx.fill();

    ctx.fillStyle = accentStart;
    ctx.globalAlpha = 0.22;
    ctx.fillRect(cx - radius, cy - radius, diameter, radius * 0.25);
    ctx.globalAlpha = 1;
  }
  ctx.restore();

  ctx.save();
  ctx.beginPath();
  ctx.arc(cx, cy, radius - 0.5, 0, Math.PI * 2);
  ctx.strokeStyle = ink.avatarRing;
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
  const baselineY = topY + Math.max(measuredAscent, fontSize * 0.86) + fontSize * 0.10;
  ctx.fillText(text, x, baselineY);
}

/**
 * Renders the unified Flex Card to a 2D canvas context with 1:1 parity against `FlexCard.svelte`.
 */
export function renderFlexCardToContext(
  ctx: FlexCanvasContext,
  coverImage: FlexImageDrawable,
  payload: FlexCardRenderPayload,
  avatarImage: FlexImageDrawable = null
): void {
  const { resolved, width, height } = payload;
  const layout = computeFlexCardLayout(
    width,
    height,
    resolved.aspectRatio,
    resolved.shadowEnabled,
    resolved.coverPlacement
  );
  const { cardRect, shadow, infoRect } = layout;
  const palette = resolved.surfacePalette;
  const { ink } = resolved;

  ctx.clearRect(0, 0, width, height);

  // 1. Pre-clip outer elevation drop shadow + subtle ambient edge glow (strictly Shadow ON only).
  if (shadow.enabled) {
    ctx.save();
    ctx.shadowColor = `rgba(${palette.glowRgb}, ${shadow.glowAlpha})`;
    ctx.shadowBlur = shadow.glowBlur;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = 0;
    traceRoundedRect(ctx, cardRect.x, cardRect.y, cardRect.width, cardRect.height, cardRect.radius);
    ctx.fillStyle = palette.surfaceHex;
    ctx.fill();
    ctx.restore();

    ctx.save();
    ctx.shadowColor = shadow.keyColor;
    ctx.shadowBlur = shadow.keyBlur;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = shadow.keyOffsetY;
    traceRoundedRect(ctx, cardRect.x, cardRect.y, cardRect.width, cardRect.height, cardRect.radius);
    ctx.fillStyle = palette.surfaceHex;
    ctx.fill();
    ctx.restore();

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

  // 2. Clipped card surface
  ctx.save();
  traceRoundedRect(ctx, cardRect.x, cardRect.y, cardRect.width, cardRect.height, cardRect.radius);
  ctx.clip();
  ctx.translate(cardRect.x, cardRect.y);

  // 2a. Base surface + optional 90%-blurred cover art backdrop behind text zone
  ctx.fillStyle = palette.surfaceHex;
  ctx.fillRect(0, 0, cardRect.width, cardRect.height);
  if (resolved.infoBgMode === "blur" && coverImage) {
    drawBlurredCoverBackdrop(ctx, coverImage, cardRect.width, cardRect.height, resolved.coverTransform);
  }

  // 2b. Rule 1: Dominant original high-quality cover art (`object-cover`, zero stretch)
  drawSharpCoverLayer(ctx, coverImage, layout, resolved);

  // 2c. Soft gradient scrim blending cover into info surface (ALWAYS ON, even Shadow OFF)
  const [s0, s1, s2, s3] = layout.scrimStops;
  const scrim =
    layout.direction === "row"
      ? layout.coverPlacement === "end"
        ? ctx.createLinearGradient(cardRect.width, 0, 0, 0)
        : ctx.createLinearGradient(0, 0, cardRect.width, 0)
      : layout.coverPlacement === "end"
        ? ctx.createLinearGradient(0, cardRect.height, 0, 0)
        : ctx.createLinearGradient(0, 0, 0, cardRect.height);

  if (resolved.infoBgMode === "blur") {
    scrim.addColorStop(0, `rgba(${palette.surfaceRgb}, 0)`);
    scrim.addColorStop(s0, `rgba(${palette.surfaceRgb}, 0)`);
    scrim.addColorStop(s1, `rgba(${palette.surfaceRgb}, 0.24)`);
    scrim.addColorStop(s2, `rgba(${palette.surfaceRgb}, 0.56)`);
    scrim.addColorStop(s3, `rgba(${palette.surfaceRgb}, 0.68)`);
    scrim.addColorStop(1, `rgba(${palette.surfaceRgb}, 0.74)`);
  } else {
    scrim.addColorStop(0, `rgba(${palette.surfaceRgb}, 0)`);
    scrim.addColorStop(s0, `rgba(${palette.surfaceRgb}, 0)`);
    scrim.addColorStop(s1, `rgba(${palette.surfaceRgb}, 0.28)`);
    scrim.addColorStop(s2, `rgba(${palette.surfaceRgb}, 0.74)`);
    scrim.addColorStop(s3, `rgba(${palette.surfaceRgb}, 0.96)`);
    scrim.addColorStop(1, `rgb(${palette.surfaceRgb})`);
  }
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

  // 3a. Pre-compute Bottom Review Block height (avatar + optional fixed bold name + italic comment)
  const hasReview = resolved.personalNote.length > 0;
  const hasReviewerName = hasReview && resolved.reviewerNameDisplayed.length > 0;
  let reviewLines: string[] = [];
  let reviewBoxH = 0;
  let reviewBoxY = infoBottomY;
  const nameFontSpec = `700 ${layout.reviewerNameFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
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
    const nameBlockH = hasReviewerName
      ? layout.reviewerNameLineHeight + layout.reviewerNameGap
      : 0;
    const textBlockH = Math.max(
      layout.avatarSize,
      nameBlockH + reviewLines.length * layout.commentLineHeight
    );
    reviewBoxH = textBlockH + layout.reviewPadY * 2;
    reviewBoxY = infoBottomY - reviewBoxH;
    ctx.restore();
  }

  let cursorY = infoRect.y + layout.infoContentTopPad;

  // 3b. Rule 3: Title Legibility (max 2 lines, ellipsis, Vietnamese diacritic-safe line-height)
  ctx.save();
  ctx.font = `800 ${layout.titleFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
  ctx.fillStyle = ink.textPrimary;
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

  // 3c. Rule 4: Reading Progress Row (book icon + "{pct}%" + pill progress bar)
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
  ctx.fillStyle = ink.textPrimary;
  ctx.textAlign = "left";
  ctx.textBaseline = "middle";
  ctx.fillText(pctText, pctX, rowCenterY + layout.progressFontSize * 0.04);

  const barX = pctX + pctWidth + layout.progressRowGap;
  const barW = Math.max(24, contentX + contentW - barX);
  const barH = layout.progressBarHeight;
  const barY = rowCenterY - barH / 2;

  traceRoundedRect(ctx, barX, barY, barW, barH, barH / 2);
  ctx.fillStyle = ink.trackBg;
  ctx.fill();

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

  cursorY += Math.max(layout.progressIconSize, layout.progressFontSize) + layout.tagTopGap;

  // 3d. Rule 5: Multi-line Wrapping Tags (max 3 lines) + "+{N}" Overflow Pill
  const tagAvailBottomY = hasReview ? reviewBoxY - layout.sectionGap * 0.6 : infoBottomY;
  const availTagH = tagAvailBottomY - cursorY;
  const maxLinesBySpace =
    availTagH >= layout.tagHeight
      ? Math.min(
          layout.maxTagLines,
          Math.max(
            1,
            Math.floor((availTagH + layout.tagGapY) / (layout.tagHeight + layout.tagGapY))
          )
        )
      : 0;

  if (resolved.selectedTags.length > 0 && maxLinesBySpace > 0) {
    ctx.save();
    const tagFont = `600 ${layout.tagFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
    ctx.font = tagFont;
    const tagLayout = computeTagLinesLayout(
      resolved.selectedTags,
      contentW,
      layout.tagPadX,
      layout.tagGapX,
      maxLinesBySpace,
      (s) => ctx.measureText(s).width
    );

    let ty = cursorY;
    for (const row of tagLayout.rows) {
      let tx = contentX;
      for (const chip of row) {
        traceRoundedRect(ctx, tx, ty, chip.width, layout.tagHeight, layout.tagHeight / 2);
        ctx.fillStyle = chip.isOverflow ? ink.tagOverflowBg : ink.tagBg;
        ctx.fill();
        ctx.strokeStyle = chip.isOverflow ? ink.tagOverflowBorder : ink.tagBorder;
        ctx.lineWidth = Math.max(1, layout.shortEdge * 0.0014);
        ctx.stroke();

        ctx.font = chip.isOverflow
          ? `700 ${layout.tagFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`
          : tagFont;
        ctx.fillStyle = chip.isOverflow ? ink.tagOverflowText : ink.tagText;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(
          chip.label,
          tx + chip.width / 2,
          ty + layout.tagHeight / 2 + layout.tagFontSize * 0.03
        );
        tx += chip.width + layout.tagGapX;
      }
      ty += layout.tagHeight + layout.tagGapY;
    }
    ctx.restore();
  }

  // 3e. Rule 6: Bottom Review Block (avatar + optional fixed bold reviewer name + italic comment)
  if (hasReview && reviewLines.length > 0) {
    ctx.save();
    traceRoundedRect(ctx, contentX, reviewBoxY, contentW, reviewBoxH, layout.reviewRadius);
    ctx.fillStyle = ink.reviewBg;
    ctx.fill();
    ctx.strokeStyle = ink.reviewBorder;
    ctx.lineWidth = Math.max(1, layout.shortEdge * 0.0015);
    ctx.stroke();

    const avatarCx = contentX + layout.reviewPadX + layout.avatarSize / 2;
    const avatarCy = reviewBoxY + reviewBoxH / 2;
    drawCircularAvatar(
      ctx,
      avatarCx,
      avatarCy,
      layout.avatarSize,
      avatarImage,
      ink,
      palette.accentStart
    );

    const textX = contentX + layout.reviewPadX + layout.avatarSize + layout.reviewGap;
    const textMaxW = Math.max(
      32,
      contentW - layout.reviewPadX * 2 - layout.avatarSize - layout.reviewGap
    );
    const nameBlockH = hasReviewerName
      ? layout.reviewerNameLineHeight + layout.reviewerNameGap
      : 0;
    const combinedH = nameBlockH + reviewLines.length * layout.commentLineHeight;
    let textY = reviewBoxY + (reviewBoxH - combinedH) / 2;

    if (hasReviewerName) {
      ctx.font = nameFontSpec;
      ctx.fillStyle = ink.textPrimary;
      ctx.textAlign = "left";
      ctx.textBaseline = "alphabetic";
      const fittedName = truncateTextToWidth(
        resolved.reviewerNameDisplayed,
        textMaxW,
        (s) => ctx.measureText(s).width
      );
      drawBaselineLine(ctx, fittedName, textX, textY, layout.reviewerNameFontSize);
      textY += nameBlockH;
    }

    ctx.font = reviewFontSpec;
    ctx.fillStyle = ink.textSecondary;
    ctx.textAlign = "left";
    ctx.textBaseline = "alphabetic";
    for (const line of reviewLines) {
      drawBaselineLine(ctx, line, textX, textY, layout.commentFontSize);
      textY += layout.commentLineHeight;
    }
    ctx.restore();
  }

  // 4. Rule 2: Fixed Top-Right RtMaga Brand Pill (pinned every aspect ratio, contrast-safe)
  ctx.save();
  const brandWordmark = "RtMaga";
  ctx.font = `700 ${layout.brandFontSize.toFixed(2)}px ${FLEX_CARD_FONT_STACK}`;
  const brandTextW = ctx.measureText(brandWordmark).width;
  const brandPillW = layout.brandPadX * 2 + layout.brandIconSize + layout.brandGap + brandTextW;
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
  ctx.fillStyle = "rgba(9, 11, 16, 0.74)";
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
  ctx.strokeStyle = shadow.enabled ? ink.cardBorderShadowOn : ink.cardBorderShadowOff;
  ctx.lineWidth = Math.max(1, layout.shortEdge * 0.0018);
  ctx.stroke();
  ctx.restore();

  ctx.restore();
}
