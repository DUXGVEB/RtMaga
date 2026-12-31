pub const SCROLL_NO_GROWTH_CHECKS: usize = 2;
pub const STORY_CANVAS_MIN_WIDTH_RATIO: f64 = 0.3;
pub const STORY_CANVAS_MIN_HEIGHT_PX: u32 = 200;
pub const SETTLE_INTERVAL_MS: u64 = 100;
pub const SETTLE_MAX_WAIT_MS: u64 = 1500;
pub const SCROLL_OVERLAP_RATIO: f64 = 0.1;
pub const MAX_SLICE_HEIGHT_PX: u32 = 4096;
pub const MAX_PAGES_PER_CHAPTER: usize = 300;
pub const MAX_CAPTURE_SECONDS: u64 = 24;
pub const CHAPTER_PIPELINE_HARD_TIMEOUT_SECS: u64 = 23;
pub const CHAPTER_HTML_FETCH_TIMEOUT_SECS: u64 = 7;
pub const LAYER3_API_FETCH_TIMEOUT_SECS: u64 = 3;
pub const IMAGE_DOWNLOAD_TIMEOUT_SECS: u64 = 6;
pub const TRANSFER_CHUNK_BYTES: usize = 262_144;
pub const BLANK_RETRY: usize = 3;
pub const PROGRESS_UPDATE_MIN_INTERVAL_MS: u64 = 1000;
pub const MAX_QUEUED_EXPLICIT_JOBS: usize = 5;
pub const MIN_FREE_STORAGE_MB: u64 = 200;
pub const NETWORK_WAIT_MAX_SECONDS: u64 = 90;
pub const RENDERER_RESTART_MAX: usize = 1;
pub const BACKGROUND_PAUSE_MAX_MIN: u64 = 10;
pub const READ_FINISH_RATIO: f64 = 0.95;
pub const PREFETCH_RETRY_MAX: usize = 1;
pub const NOTIFICATION_LIST_MAX: usize = 100;
pub const HOOK_RELOAD_MAX: usize = 1;
pub const INTERCEPT_FETCH_TIMEOUT_SECONDS: u64 = 8;
pub const INTERCEPT_MAX_IMAGE_MB: u64 = 20;

pub const MAX_RETRY_ROUNDS: usize = 2;
pub const MAX_CONCURRENT_IMAGE_DOWNLOADS: usize = 8;
pub const MIN_VALID_IMAGE_BYTES: usize = 128;
pub const PNG_TO_WEBP_THRESHOLD_BYTES: usize = 5 * 1024 * 1024;
pub const WEBP_QUALITY: f32 = 0.95;
pub const OFFSCREEN_WEBVIEW_IDLE_SECS: u64 = 30;
pub const ENGINE_TUNE_MIN_LEVEL: i8 = -40;
pub const ENGINE_TUNE_MAX_LEVEL: i8 = 40;
pub const ENGINE_TUNE_WATCHDOG_SECS: u64 = 60;
pub const ENGINE_TUNE_PREVIEW_MAX_IMAGES: usize = 10;
pub const ENGINE_TUNE_MAX_SELECTOR_LEN: usize = 240;
pub const ENGINE_TUNE_MAX_SAMPLES: usize = 32;
pub const ENGINE_TUNE_HOLD_MS: u64 = 200;
pub const RETRY_BACKOFF_MS: [u64; 3] = [150, 350, 700];
pub const ROTATING_USER_AGENTS: [&str; 3] = [
    "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Mobile Safari/537.36",
    "Mozilla/5.0 (Linux; Android 15; SM-S928B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Mobile Safari/537.36",
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
];
