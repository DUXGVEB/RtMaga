use mangacore::ai_translate::{
    ReadingDirection, SfxMode, TranslationEngineKind, TranslationStyle, default_model_for_engine,
    normalize_local_nmt_pack_id,
};
use mangacore::{DohConfig, HeadlessPolicy, MAX_SPEED_LIMIT_KBPS, ProxyConfig};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum Language {
    #[default]
    En,
    Vi,
    Zh,
    Ja,
    Ru,
    Ko,
    Th,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum NavDestination {
    Home,
    Sources,
    Bookmarks,
    History,
    Settings,
}

const DEFAULT_NAV_ORDER: [NavDestination; 5] = [
    NavDestination::Home,
    NavDestination::Sources,
    NavDestination::Bookmarks,
    NavDestination::History,
    NavDestination::Settings,
];

fn normalize_nav_order(input: &[NavDestination]) -> Vec<NavDestination> {
    let mut out = Vec::with_capacity(DEFAULT_NAV_ORDER.len());
    for dest in input {
        if !out.contains(dest) {
            out.push(*dest);
        }
    }
    for dest in DEFAULT_NAV_ORDER {
        if !out.contains(&dest) {
            out.push(dest);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum BackgroundMediaKind {
    #[default]
    None,
    Image,
    Video,
}

pub(crate) const DEFAULT_BACKGROUND_BLUR_PX: u8 = 6;

pub(crate) const MAX_BACKGROUND_BLUR_PX: u8 = 24;

pub(crate) fn is_safe_background_filename(raw: &str) -> bool {
    let trimmed = raw.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 128
        && !trimmed.starts_with('.')
        && !trimmed.contains("..")
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CustomBackgroundSettings {
    pub kind: BackgroundMediaKind,
    pub file_name: Option<String>,
    pub mime_type: Option<String>,
    pub revision: u64,
    pub light_blur_px: u8,
    pub dark_blur_px: u8,
    pub video_muted: bool,
}

impl Default for CustomBackgroundSettings {
    fn default() -> Self {
        Self {
            kind: BackgroundMediaKind::None,
            file_name: None,
            mime_type: None,
            revision: 0,
            light_blur_px: DEFAULT_BACKGROUND_BLUR_PX,
            dark_blur_px: DEFAULT_BACKGROUND_BLUR_PX,
            video_muted: true,
        }
    }
}

impl CustomBackgroundSettings {
    pub(crate) fn sanitized(mut self) -> Self {
        self.light_blur_px = self.light_blur_px.min(MAX_BACKGROUND_BLUR_PX);
        self.dark_blur_px = self.dark_blur_px.min(MAX_BACKGROUND_BLUR_PX);
        self.file_name = self
            .file_name
            .map(|s| s.trim().to_owned())
            .filter(|s| is_safe_background_filename(s));
        self.mime_type = self
            .mime_type
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s.len() <= 64);
        if self.kind == BackgroundMediaKind::None || self.file_name.is_none() {
            self.kind = BackgroundMediaKind::None;
            self.file_name = None;
            self.mime_type = None;
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct UiCustomizationSettings {
    pub nav_order: Vec<NavDestination>,
    pub background: CustomBackgroundSettings,
}

impl Default for UiCustomizationSettings {
    fn default() -> Self {
        Self {
            nav_order: DEFAULT_NAV_ORDER.to_vec(),
            background: CustomBackgroundSettings::default(),
        }
    }
}

impl UiCustomizationSettings {
    pub(crate) fn sanitized(mut self) -> Self {
        self.nav_order = normalize_nav_order(&self.nav_order);
        self.background = self.background.sanitized();
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "value", rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ImageWidth {
    FitWindow,
    Percent(u8),
    Px(u16),
}

impl Default for ImageWidth {
    fn default() -> Self {
        Self::Px(800)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ReaderBg {
    #[default]
    Dark,
    Light,
    FollowTheme,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct VerticalModeSettings {
    pub page_gap_px: u8,
    pub dim_unfocused: bool,
    pub dim_level: u8,
    pub no_gap_mode: bool,
}

impl Default for VerticalModeSettings {
    fn default() -> Self {
        Self {
            page_gap_px: 8,
            dim_unfocused: false,
            dim_level: 50,
            no_gap_mode: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum OrientationLockMode {
    #[default]
    Auto,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum FloatingEdge {
    Left,
    #[default]
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FloatingButtonPosition {
    pub edge: FloatingEdge,
    pub vertical_percent: u8,
}

impl Default for FloatingButtonPosition {
    fn default() -> Self {
        Self {
            edge: FloatingEdge::Right,
            vertical_percent: 82,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct FloatingButtonsSettings {
    pub scroll_to_top_screens: Vec<String>,
    pub scroll_to_top: FloatingButtonPosition,
    pub show_reader_settings: bool,
    pub reader_settings: FloatingButtonPosition,
    pub show_orientation_lock: bool,
    pub orientation_lock: FloatingButtonPosition,
    pub auto_dim_in_reader: bool,
}

const VALID_FLOATING_SCREENS: [&str; 8] = [
    "home",
    "sources",
    "browse",
    "bookmarks",
    "history",
    "manga",
    "reader",
    "settings",
];

impl Default for FloatingButtonsSettings {
    fn default() -> Self {
        Self {
            scroll_to_top_screens: VALID_FLOATING_SCREENS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            scroll_to_top: FloatingButtonPosition {
                edge: FloatingEdge::Right,
                vertical_percent: 82,
            },
            show_reader_settings: true,
            reader_settings: FloatingButtonPosition {
                edge: FloatingEdge::Right,
                vertical_percent: 68,
            },
            show_orientation_lock: true,
            orientation_lock: FloatingButtonPosition {
                edge: FloatingEdge::Right,
                vertical_percent: 54,
            },
            auto_dim_in_reader: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct DeviceSettings {
    pub custom_name: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum DoubleTapAction {
    #[default]
    Zoom,
    ToggleToolbar,
    NextPage,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ReaderBehaviorSettings {
    pub keep_screen_on: bool,
    pub skip_broken_images: bool,
    pub auto_mark_read_on_open: bool,
    pub double_tap_action: DoubleTapAction,
    pub vertical_margin_px: u8,
    pub navigation_speed: u8,
}

impl Default for ReaderBehaviorSettings {
    fn default() -> Self {
        Self {
            keep_screen_on: true,
            skip_broken_images: false,
            auto_mark_read_on_open: false,
            double_tap_action: DoubleTapAction::Zoom,
            vertical_margin_px: 0,
            navigation_speed: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ReaderSettings {
    pub width: ImageWidth,
    pub gap_px: u8,
    pub preload_images: u8,
    pub auto_next_chapter: bool,
    pub auto_webtoon_detect: bool,
    pub orientation_lock: OrientationLockMode,
    pub reader_bg: ReaderBg,
    pub vertical: VerticalModeSettings,
    pub behavior: ReaderBehaviorSettings,
}

impl Default for ReaderSettings {
    fn default() -> Self {
        Self {
            width: ImageWidth::default(),
            gap_px: 8,
            preload_images: 6,
            auto_next_chapter: true,
            auto_webtoon_detect: true,
            orientation_lock: OrientationLockMode::Auto,
            reader_bg: ReaderBg::Dark,
            vertical: VerticalModeSettings::default(),
            behavior: ReaderBehaviorSettings::default(),
        }
    }
}

impl ReaderSettings {
    pub(crate) fn sanitized(mut self) -> Self {
        self.width = match self.width {
            ImageWidth::FitWindow => ImageWidth::FitWindow,
            ImageWidth::Percent(p) => ImageWidth::Percent(p.clamp(30, 100)),
            ImageWidth::Px(px) => ImageWidth::Px(px.clamp(400, 2000)),
        };

        let default_gap = VerticalModeSettings::default().page_gap_px;
        if self.vertical.page_gap_px == default_gap && self.gap_px != default_gap && self.gap_px > 0
        {
            self.vertical.page_gap_px = self.gap_px;
        }
        self.vertical.page_gap_px = self.vertical.page_gap_px.min(48);
        self.vertical.dim_level = self.vertical.dim_level.min(100);
        self.gap_px = self.vertical.page_gap_px;

        self.preload_images = self.preload_images.clamp(5, 8);
        self.behavior.vertical_margin_px = self.behavior.vertical_margin_px.min(64);
        self.behavior.navigation_speed = self.behavior.navigation_speed.clamp(1, 10);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum BackgroundNetworkPolicy {
    #[default]
    Any,
    WifiOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum CompletedCheckPolicy {
    #[default]
    Skip,
    Include,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct UpdateSettings {
    pub enabled: bool,
    pub interval_hours: u8,
    pub notify_windows: bool,
    pub check_app_updates: bool,
    pub background_network: BackgroundNetworkPolicy,
    pub completed_policy: CompletedCheckPolicy,
    pub last_prompted_app_version: Option<String>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_hours: 6,
            notify_windows: true,
            check_app_updates: true,
            background_network: BackgroundNetworkPolicy::Any,
            completed_policy: CompletedCheckPolicy::Skip,
            last_prompted_app_version: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct SourceSettings {
    pub headless_enabled: bool,
    pub max_conn_per_host: u8,
    pub speed_limit_kbps: u32,
}

impl Default for SourceSettings {
    fn default() -> Self {
        Self {
            headless_enabled: true,
            max_conn_per_host: 4,
            speed_limit_kbps: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum SettingsSection {
    Appearance,
    Device,
    Reader,
    Floating,
    Accessibility,
    Network,
    Updates,
    Sources,
    Cache,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum OneHandedMode {
    #[default]
    Default,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum BatterySaverMode {
    #[default]
    Off,
    Fps60,
    Fps30,
}

impl BatterySaverMode {
    pub(crate) const fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }

    pub(crate) const fn target_fps(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Fps60 => 60,
            Self::Fps30 => 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AccessibilitySettings {
    pub one_handed_mode: OneHandedMode,
    pub reduce_motion: bool,
    pub battery_saver: BatterySaverMode,
    pub auto_battery_saver: bool,
}

impl Default for AccessibilitySettings {
    fn default() -> Self {
        Self {
            one_handed_mode: OneHandedMode::Default,
            reduce_motion: false,
            battery_saver: BatterySaverMode::Off,
            auto_battery_saver: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct CacheSettings {
    pub max_mb: u32,
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self { max_mb: 128 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ReadingNotificationPrivacyMode {
    #[default]
    Auto,
    Always,
    Off,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ReadingNotificationSettings {
    pub enabled: bool,
    pub privacy_mode: ReadingNotificationPrivacyMode,
}

impl Default for ReadingNotificationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            privacy_mode: ReadingNotificationPrivacyMode::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum OverlayMode {
    #[default]
    Replace,
    PeekBilingual,
    Original,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum TranslateTriggerMode {
    #[default]
    ManualPage,
    AutoChapter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum ModelDownloadNetwork {
    #[default]
    WifiOnly,
    AnyNetwork,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub(crate) enum HonorificsMode {
    #[default]
    Keep,
    Adapt,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct UrlDiscoverySettings {
    pub custom_search_endpoint: Option<String>,
    pub custom_search_api_key: Option<String>,
    pub default_non_canvas_only: bool,
}

impl UrlDiscoverySettings {
    pub(crate) fn sanitized(mut self) -> Self {
        self.custom_search_endpoint = sanitize_opt_string(self.custom_search_endpoint, 512);
        self.custom_search_api_key = sanitize_opt_string(self.custom_search_api_key, 256);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct AiTranslationSettings {
    pub engine: TranslationEngineKind,
    pub source_lang: String,
    pub target_lang: String,
    pub reading_direction: ReadingDirection,
    pub translation_style: TranslationStyle,
    pub honorifics_mode: HonorificsMode,
    pub use_chapter_context: bool,
    pub sfx_mode: SfxMode,
    pub overlay_mode: OverlayMode,
    pub font_scale_percent: u8,
    pub mask_opacity_percent: u8,
    pub trigger_mode: TranslateTriggerMode,
    pub auto_fallback_to_google: bool,
    pub model_download_network: ModelDownloadNetwork,
    pub local_nmt_model: String,
    pub local_slm_endpoint: Option<String>,
    pub local_slm_model_path: Option<String>,
    pub gemini_model: String,
    pub gemini_api_key: Option<String>,
    pub groq_model: String,
    pub groq_api_key: Option<String>,
    pub openrouter_model: String,
    pub openrouter_api_key: Option<String>,
    pub debug_api_base_override: Option<String>,
}

impl Default for AiTranslationSettings {
    fn default() -> Self {
        Self {
            engine: TranslationEngineKind::GoogleTranslate,
            source_lang: "auto".to_owned(),
            target_lang: String::new(),
            reading_direction: ReadingDirection::Auto,
            translation_style: TranslationStyle::Natural,
            honorifics_mode: HonorificsMode::Keep,
            use_chapter_context: true,
            sfx_mode: SfxMode::Skip,
            overlay_mode: OverlayMode::Replace,
            font_scale_percent: 100,
            mask_opacity_percent: 100,
            trigger_mode: TranslateTriggerMode::ManualPage,
            auto_fallback_to_google: true,
            model_download_network: ModelDownloadNetwork::WifiOnly,
            local_nmt_model: default_model_for_engine(TranslationEngineKind::LocalNmt).to_owned(),
            local_slm_endpoint: None,
            local_slm_model_path: None,
            gemini_model: default_model_for_engine(TranslationEngineKind::Gemini).to_owned(),
            gemini_api_key: None,
            groq_model: default_model_for_engine(TranslationEngineKind::Groq).to_owned(),
            groq_api_key: None,
            openrouter_model: default_model_for_engine(TranslationEngineKind::OpenRouter)
                .to_owned(),
            openrouter_api_key: None,
            debug_api_base_override: None,
        }
    }
}

fn sanitize_opt_string(raw: Option<String>, max_chars: usize) -> Option<String> {
    raw.and_then(|s| {
        let trimmed: String = s.trim().chars().take(max_chars).collect();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    })
}

fn sanitize_model_id(raw: &str, fallback: &str) -> String {
    let trimmed: String = raw.trim().chars().take(128).collect();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed
    }
}

impl AiTranslationSettings {
    pub(crate) fn sanitized(mut self) -> Self {
        self.source_lang = sanitize_model_id(&self.source_lang, "auto");
        self.target_lang = self.target_lang.trim().chars().take(16).collect();
        self.font_scale_percent = self.font_scale_percent.clamp(80, 130);
        self.mask_opacity_percent = self.mask_opacity_percent.clamp(75, 100);
        self.local_nmt_model = normalize_local_nmt_pack_id(&self.local_nmt_model).to_owned();
        self.local_slm_endpoint = sanitize_opt_string(self.local_slm_endpoint, 256);
        self.local_slm_model_path = sanitize_opt_string(self.local_slm_model_path, 512);
        self.gemini_model = sanitize_model_id(
            &self.gemini_model,
            default_model_for_engine(TranslationEngineKind::Gemini),
        );
        self.gemini_api_key = sanitize_opt_string(self.gemini_api_key, 256);
        self.groq_model = sanitize_model_id(
            &self.groq_model,
            default_model_for_engine(TranslationEngineKind::Groq),
        );
        self.groq_api_key = sanitize_opt_string(self.groq_api_key, 256);
        self.openrouter_model = sanitize_model_id(
            &self.openrouter_model,
            default_model_for_engine(TranslationEngineKind::OpenRouter),
        );
        if self.openrouter_model == "qwen/qwen-2.5-7b-instruct" {
            "qwen/qwen3-32b".clone_into(&mut self.openrouter_model);
        }
        self.openrouter_api_key = sanitize_opt_string(self.openrouter_api_key, 256);
        self.debug_api_base_override = sanitize_opt_string(self.debug_api_base_override, 256);
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Settings {
    pub language: Language,
    pub theme: Theme,
    pub ui: UiCustomizationSettings,
    pub device: DeviceSettings,
    pub reader: ReaderSettings,
    pub floating: FloatingButtonsSettings,
    pub accessibility: AccessibilitySettings,
    pub updates: UpdateSettings,
    pub reading_notification: ReadingNotificationSettings,
    pub sources: SourceSettings,
    pub doh: DohConfig,
    pub proxy: ProxyConfig,
    pub cache: CacheSettings,
    pub url_discovery: UrlDiscoverySettings,
    pub ai_translation: AiTranslationSettings,
}

fn sanitize_floating_pos(pos: &mut FloatingButtonPosition) {
    pos.vertical_percent = pos.vertical_percent.clamp(10, 90);
}

impl Settings {
    pub(crate) fn sanitized(mut self) -> Self {
        self.ui = self.ui.sanitized();
        self.device.custom_name = self.device.custom_name.and_then(|raw| {
            let trimmed: String = raw.trim().chars().take(48).collect();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });

        self.reader = self.reader.sanitized();

        let mut clean_screens: Vec<String> = Vec::with_capacity(VALID_FLOATING_SCREENS.len());
        for screen in &self.floating.scroll_to_top_screens {
            let lower = screen.trim().to_ascii_lowercase();
            if VALID_FLOATING_SCREENS.contains(&lower.as_str()) && !clean_screens.contains(&lower) {
                clean_screens.push(lower);
            }
        }
        self.floating.scroll_to_top_screens = clean_screens;
        sanitize_floating_pos(&mut self.floating.scroll_to_top);
        sanitize_floating_pos(&mut self.floating.reader_settings);
        sanitize_floating_pos(&mut self.floating.orientation_lock);

        self.updates.interval_hours = self.updates.interval_hours.clamp(1, 48);
        self.updates.last_prompted_app_version =
            sanitize_opt_string(self.updates.last_prompted_app_version, 64);
        self.sources.max_conn_per_host = self.sources.max_conn_per_host.clamp(1, 8);
        self.sources.speed_limit_kbps = self.sources.speed_limit_kbps.min(MAX_SPEED_LIMIT_KBPS);
        self.doh = self.doh.sanitized();
        self.proxy = self.proxy.sanitized();
        self.cache.max_mb = self.cache.max_mb.clamp(64, 10_240);
        self.url_discovery = self.url_discovery.sanitized();
        self.ai_translation = self.ai_translation.sanitized();
        self
    }

    pub(crate) const BATTERY_SAVER_SPEED_CAP_KBPS: u32 = 512;
    pub(crate) const BATTERY_SAVER_MAX_CONN_PER_HOST: u8 = 2;

    pub(crate) const fn is_battery_saver_active(&self) -> bool {
        self.accessibility.battery_saver.is_active()
    }

    pub(crate) const fn effective_speed_limit_kbps(&self) -> u32 {
        let user_limit = self.sources.speed_limit_kbps;
        if !self.is_battery_saver_active() {
            return user_limit;
        }
        if user_limit == 0 || user_limit > Self::BATTERY_SAVER_SPEED_CAP_KBPS {
            Self::BATTERY_SAVER_SPEED_CAP_KBPS
        } else {
            user_limit
        }
    }

    pub(crate) const fn effective_max_conn_per_host(&self) -> u8 {
        let user_conn = self.sources.max_conn_per_host;
        if !self.is_battery_saver_active() {
            return user_conn;
        }
        if user_conn > Self::BATTERY_SAVER_MAX_CONN_PER_HOST {
            Self::BATTERY_SAVER_MAX_CONN_PER_HOST
        } else {
            user_conn
        }
    }

    pub(crate) fn effective_local_nmt_model(&self) -> &str {
        if self.is_battery_saver_active() {
            "mlkit_fast"
        } else {
            self.ai_translation.local_nmt_model.as_str()
        }
    }

    pub(crate) fn reset_section(&mut self, section: SettingsSection) {
        match section {
            SettingsSection::Appearance => {
                self.language = Language::default();
                self.theme = Theme::default();
                self.ui = UiCustomizationSettings::default();
            }
            SettingsSection::Device => {
                self.device = DeviceSettings::default();
            }
            SettingsSection::Reader => {
                self.reader = ReaderSettings::default();
            }
            SettingsSection::Floating => {
                self.floating = FloatingButtonsSettings::default();
            }
            SettingsSection::Accessibility => {
                self.accessibility = AccessibilitySettings::default();
            }
            SettingsSection::Network => {
                self.doh = DohConfig::default();
                self.proxy = ProxyConfig::default();
            }
            SettingsSection::Updates => {
                self.updates = UpdateSettings::default();
            }
            SettingsSection::Sources => {
                self.sources = SourceSettings::default();
            }
            SettingsSection::Cache => {
                self.cache = CacheSettings::default();
            }
        }
    }

    pub(crate) fn redacted_for_diagnostics(&self) -> serde_json::Value {
        serde_json::json!({
            "language": self.language,
            "theme": self.theme,
            "ui": {
                "navOrder": self.ui.nav_order,
                "backgroundKind": self.ui.background.kind,
                "backgroundLightBlurPx": self.ui.background.light_blur_px,
                "backgroundDarkBlurPx": self.ui.background.dark_blur_px,
                "backgroundVideoMuted": self.ui.background.video_muted,
            },
            "reader": {
                "preloadImages": self.reader.preload_images,
                "autoNextChapter": self.reader.auto_next_chapter,
                "autoWebtoonDetect": self.reader.auto_webtoon_detect,
                "orientationLock": self.reader.orientation_lock,
                "verticalNoGap": self.reader.vertical.no_gap_mode,
                "verticalMarginPx": self.reader.behavior.vertical_margin_px,
                "navigationSpeed": self.reader.behavior.navigation_speed,
                "doubleTapAction": self.reader.behavior.double_tap_action,
                "keepScreenOn": self.reader.behavior.keep_screen_on,
                "skipBrokenImages": self.reader.behavior.skip_broken_images,
                "autoMarkReadOnOpen": self.reader.behavior.auto_mark_read_on_open,
            },
            "sources": {
                "headlessEnabled": self.sources.headless_enabled,
                "maxConnPerHost": self.sources.max_conn_per_host,
                "speedLimitKbps": self.sources.speed_limit_kbps,
            },
            "doh": {
                "enabled": self.doh.enabled,
                "providerId": self.doh.provider_id,
                "profileId": self.doh.profile_id,
                "hasCustomAccountId": self.doh.custom_profile_id.is_some(),
                "allowSystemFallback": self.doh.allow_system_fallback,
            },
            "proxy": {
                "enabled": self.proxy.enabled,
                "protocol": self.proxy.default_proxy.protocol,
                "hasCustomHost": !self.proxy.default_proxy.host.trim().is_empty(),
                "hasAuth": self.proxy.default_proxy.username.is_some() || self.proxy.default_proxy.password.is_some(),
                "domainRuleCount": self.proxy.domain_rules.len(),
                "allowDirectFallback": self.proxy.allow_direct_fallback,
            },
            "cache": {
                "maxMb": self.cache.max_mb,
            },
            "readingNotification": {
                "enabled": self.reading_notification.enabled,
                "privacyMode": self.reading_notification.privacy_mode,
            },
            "accessibility": {
                "oneHandedMode": self.accessibility.one_handed_mode,
                "reduceMotion": self.accessibility.reduce_motion,
                "batterySaver": self.accessibility.battery_saver,
                "autoBatterySaver": self.accessibility.auto_battery_saver,
            },
            "urlDiscovery": {
                "hasCustomSearchEndpoint": self.url_discovery.custom_search_endpoint.is_some(),
                "hasCustomSearchApiKey": self.url_discovery.custom_search_api_key.is_some(),
                "defaultNonCanvasOnly": self.url_discovery.default_non_canvas_only,
            },
            "aiTranslation": {
                "engine": self.ai_translation.engine,
                "sourceLang": self.ai_translation.source_lang,
                "targetLang": self.ai_translation.target_lang,
                "readingDirection": self.ai_translation.reading_direction,
                "translationStyle": self.ai_translation.translation_style,
                "honorificsMode": self.ai_translation.honorifics_mode,
                "sfxMode": self.ai_translation.sfx_mode,
                "overlayMode": self.ai_translation.overlay_mode,
                "fontScalePercent": self.ai_translation.font_scale_percent,
                "maskOpacityPercent": self.ai_translation.mask_opacity_percent,
                "triggerMode": self.ai_translation.trigger_mode,
                "hasGeminiKey": self.ai_translation.gemini_api_key.is_some(),
                "hasGroqKey": self.ai_translation.groq_api_key.is_some(),
                "hasOpenRouterKey": self.ai_translation.openrouter_api_key.is_some(),
            },
        })
    }

    pub(crate) fn sanitized_for_backup(&self) -> Self {
        let mut clean = self.clone().sanitized();
        clean.proxy.default_proxy.username = None;
        clean.proxy.default_proxy.password = None;
        for rule in &mut clean.proxy.domain_rules {
            if let Some(ref mut custom) = rule.custom_proxy {
                custom.username = None;
                custom.password = None;
            }
        }
        clean.doh.custom_profile_id = None;
        clean.ui.background.kind = BackgroundMediaKind::None;
        clean.ui.background.file_name = None;
        clean.ui.background.mime_type = None;
        clean.ui.background.revision = 0;
        clean.url_discovery.custom_search_api_key = None;
        clean.ai_translation.gemini_api_key = None;
        clean.ai_translation.groq_api_key = None;
        clean.ai_translation.openrouter_api_key = None;
        clean.ai_translation.debug_api_base_override = None;
        clean
    }

    pub(crate) fn headless_policy(&self) -> HeadlessPolicy {
        if self.sources.headless_enabled {
            HeadlessPolicy::Enabled
        } else {
            HeadlessPolicy::Disabled
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_horizontal_reader_config_still_deserializes() {
        let json = r#"{
            "reader": {
                "orientation": "horizontal",
                "horizontal": { "pagesPerGroup": 2, "direction": "rtl", "snapMode": "page" }
            }
        }"#;
        let parsed = serde_json::from_str::<Settings>(json)
            .expect("legacy horizontal reader config must still parse")
            .sanitized();
        assert_eq!(parsed.reader.vertical, VerticalModeSettings::default());
    }

    #[test]
    fn deserializes_legacy_and_v2_frontend_json_payloads() {
        let legacy_json = r#"{
            "theme": "dark",
            "reader": {
                "width": { "mode": "px", "value": 920 },
                "gapPx": 12,
                "preloadImages": 6,
                "autoNextChapter": false,
                "tapZonesEnabled": false,
                "readerBg": "follow_theme",
                "vertical": { "layoutMode": "vertical_grouped", "pagesPerGroup": 4 },
                "behavior": { "toolbarAutoHideSecs": 5 }
            },
            "floating": {
                "scrollToTop": { "edge": "left", "verticalPercent": 70, "horizontalOffsetPx": 24 }
            },
            "updates": { "enabled": true, "intervalHours": 3, "notifyWindows": false },
            "sources": { "headlessEnabled": false, "maxConnPerHost": 4 },
            "cache": { "maxMb": 512 }
        }"#;
        let parsed = serde_json::from_str::<Settings>(legacy_json)
            .expect("legacy payload must deserialize cleanly")
            .sanitized();
        assert_eq!(parsed.language, Language::En);
        assert_eq!(parsed.theme, Theme::Dark);
        assert_eq!(parsed.reader.vertical.page_gap_px, 12);
        assert_eq!(parsed.reader.gap_px, 12);
        assert_eq!(parsed.floating.scroll_to_top.vertical_percent, 70);
        assert!(!parsed.proxy.enabled);
        assert!(!parsed.proxy.allow_direct_fallback);
        assert!(parsed.updates.check_app_updates);

        let mut wild = Settings::default();
        wild.reader.vertical.page_gap_px = 99;
        wild.reader.vertical.dim_level = 200;
        let clamped = wild.sanitized();
        assert_eq!(clamped.reader.vertical.page_gap_px, 48);
        assert_eq!(clamped.reader.vertical.dim_level, 100);
    }

    #[test]
    fn no_gap_mode_preserves_page_gap_and_network_reset_disables_doh() {
        let mut s = Settings::default();
        assert_eq!(s.reader.vertical.page_gap_px, 8);
        assert!(!s.reader.vertical.no_gap_mode);
        assert!(!s.doh.enabled);

        s.reader.vertical.page_gap_px = 16;
        s.reader.vertical.no_gap_mode = true;
        let with_no_gap = s.sanitized();
        assert!(with_no_gap.reader.vertical.no_gap_mode);
        assert_eq!(with_no_gap.reader.vertical.page_gap_px, 16);

        let mut disabled = with_no_gap;
        disabled.reader.vertical.no_gap_mode = false;
        let restored = disabled.sanitized();
        assert!(!restored.reader.vertical.no_gap_mode);
        assert_eq!(restored.reader.vertical.page_gap_px, 16);

        let mut net = restored;
        net.doh.enabled = true;
        net.doh.provider_id = "adguard".to_owned();
        net.proxy.enabled = true;
        net.reset_section(SettingsSection::Network);
        assert!(!net.doh.enabled);
        assert_eq!(net.doh.provider_id, "cloudflare");
        assert!(!net.proxy.enabled);
    }

    #[test]
    fn ui_customization_sanitizes_nav_order_and_ignores_legacy_accents() {
        let legacy = serde_json::from_str::<Settings>(r#"{"theme":"light"}"#)
            .expect("valid legacy payload")
            .sanitized();
        assert_eq!(legacy.ui.nav_order, DEFAULT_NAV_ORDER);

        let custom_json = r#"{
            "ui": {
                "lightAccent": "25F",
                "darkAccent": "not-a-color",
                "navOrder": ["settings", "home", "home"]
            }
        }"#;
        let sanitized = serde_json::from_str::<Settings>(custom_json)
            .expect("valid custom UI payload")
            .sanitized();
        assert_eq!(
            sanitized.ui.nav_order,
            vec![
                NavDestination::Settings,
                NavDestination::Home,
                NavDestination::Sources,
                NavDestination::Bookmarks,
                NavDestination::History,
            ],
            "nav_order must deduplicate and preserve all five destinations"
        );

        let mut resettable = sanitized;
        resettable.theme = Theme::Dark;
        resettable.reset_section(SettingsSection::Appearance);
        assert_eq!(resettable.ui.nav_order, DEFAULT_NAV_ORDER);

        let diag = resettable.redacted_for_diagnostics();
        assert!(diag["ui"]["navOrder"].is_array());
    }

    #[test]
    fn accessibility_settings_serialize_reset_and_preserve_legacy_defaults() {
        let legacy = serde_json::from_str::<Settings>(r#"{"language":"vi"}"#)
            .expect("legacy payload without accessibility section must parse")
            .sanitized();
        assert_eq!(
            legacy.accessibility.one_handed_mode,
            OneHandedMode::Default,
            "default one-handed mode should be Default"
        );

        let payload = r#"{
            "accessibility": {
                "oneHandedMode": "left",
                "bubbleAutoZoom": true,
                "aiTranslationOverlay": true,
                "translationModelTier": "qwen3_vl_2b",
                "firstAiPromptSeen": true
            }
        }"#;
        let parsed = serde_json::from_str::<Settings>(payload)
            .expect("legacy accessibility payload must parse")
            .sanitized();
        assert_eq!(
            parsed.accessibility.one_handed_mode,
            OneHandedMode::Left,
            "left one-handed mode round-trips"
        );

        let serialized = serde_json::to_value(&parsed).expect("settings serialize cleanly");
        assert_eq!(
            serialized["accessibility"]["oneHandedMode"], "left",
            "OneHandedMode::Left must serialize as left"
        );

        let diag = parsed.redacted_for_diagnostics();
        assert_eq!(
            diag["accessibility"]["oneHandedMode"], "left",
            "diagnostics snapshot includes accessibility section"
        );

        let mut resettable = parsed;
        resettable.reset_section(SettingsSection::Accessibility);
        assert_eq!(
            resettable.accessibility,
            AccessibilitySettings::default(),
            "resetting accessibility restores defaults without panicking"
        );
    }

    #[test]
    fn reading_notification_settings_defaults_sanitize_and_roundtrip() {
        let legacy = serde_json::from_str::<Settings>(r#"{"language":"vi"}"#)
            .expect("legacy payload without readingNotification must parse")
            .sanitized();
        assert!(
            legacy.reading_notification.enabled,
            "reading_notification.enabled defaults to true"
        );
        assert_eq!(
            legacy.reading_notification.privacy_mode,
            ReadingNotificationPrivacyMode::Auto,
            "reading_notification.privacy_mode defaults to auto"
        );

        let custom_json = r#"{
            "readingNotification": {
                "enabled": false,
                "autoDismissMinutes": 120,
                "privacyMode": "always"
            }
        }"#;
        let parsed = serde_json::from_str::<Settings>(custom_json)
            .expect("readingNotification payload must parse")
            .sanitized();
        assert!(
            !parsed.reading_notification.enabled,
            "disabled toggle round-trips"
        );
        assert_eq!(
            parsed.reading_notification.privacy_mode,
            ReadingNotificationPrivacyMode::Always,
            "always privacy mode round-trips"
        );

        let sanitized = parsed.sanitized();

        let diag = sanitized.redacted_for_diagnostics();
        assert_eq!(
            diag["readingNotification"]["privacyMode"], "always",
            "diagnostics snapshot includes readingNotification section"
        );
    }

    #[test]
    fn ai_translation_and_url_discovery_defaults_clamp_and_redact_secrets() {
        let mut s = Settings::default();
        assert_eq!(
            s.ai_translation.engine,
            mangacore::ai_translate::TranslationEngineKind::GoogleTranslate
        );
        assert_eq!(s.ai_translation.source_lang, "auto");
        assert_eq!(s.ai_translation.target_lang, "");
        assert_eq!(s.ai_translation.font_scale_percent, 100);
        assert_eq!(s.ai_translation.mask_opacity_percent, 100);

        s.ai_translation.font_scale_percent = 250;
        s.ai_translation.mask_opacity_percent = 10;
        s.ai_translation.gemini_api_key = Some("AIza-secret-test".to_owned());
        s.ai_translation.groq_api_key = Some("gsk_secret_test".to_owned());
        s.ai_translation.openrouter_api_key = Some("sk-or-secret-test".to_owned());
        s.ai_translation.debug_api_base_override = Some("http://127.0.0.1:18765".to_owned());
        s.url_discovery.custom_search_api_key = Some("search-key-secret".to_owned());

        let sanitized = s.sanitized();
        assert_eq!(sanitized.ai_translation.font_scale_percent, 130);
        assert_eq!(sanitized.ai_translation.mask_opacity_percent, 75);

        let diag = sanitized.redacted_for_diagnostics();
        let diag_str = diag.to_string();
        assert!(!diag_str.contains("AIza-secret-test"));
        assert!(!diag_str.contains("gsk_secret_test"));
        assert!(!diag_str.contains("sk-or-secret-test"));
        assert!(!diag_str.contains("search-key-secret"));
        assert_eq!(diag["aiTranslation"]["hasGeminiKey"], true);
        assert_eq!(diag["aiTranslation"]["hasGroqKey"], true);
        assert_eq!(diag["aiTranslation"]["hasOpenRouterKey"], true);
        assert_eq!(diag["urlDiscovery"]["hasCustomSearchApiKey"], true);

        let backup = sanitized.sanitized_for_backup();
        assert!(backup.ai_translation.gemini_api_key.is_none());
        assert!(backup.ai_translation.groq_api_key.is_none());
        assert!(backup.ai_translation.openrouter_api_key.is_none());
        assert!(backup.ai_translation.debug_api_base_override.is_none());
        assert!(backup.url_discovery.custom_search_api_key.is_none());
    }
}
