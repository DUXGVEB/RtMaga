CREATE TABLE IF NOT EXISTS url_discovery_probe_cache (
    url_sha256 TEXT PRIMARY KEY,
    canonical_url TEXT NOT NULL,
    host TEXT NOT NULL,
    chapter_count INTEGER NOT NULL DEFAULT 0,
    effective_chapters INTEGER NOT NULL DEFAULT 0,
    chapter_count_estimated INTEGER NOT NULL DEFAULT 0,
    latest_chapter_label TEXT,
    canvas_status TEXT NOT NULL DEFAULT 'unknown',
    probe_latency_ms INTEGER NOT NULL DEFAULT 0,
    expires_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_url_discovery_probe_updated
    ON url_discovery_probe_cache(updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_page_ocr_cache (
    page_hash TEXT PRIMARY KEY,
    script TEXT NOT NULL,
    detected_lang TEXT NOT NULL,
    image_width INTEGER NOT NULL DEFAULT 0,
    image_height INTEGER NOT NULL DEFAULT 0,
    dialogue_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ai_page_ocr_updated
    ON ai_page_ocr_cache(updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_page_translation_cache (
    page_hash TEXT NOT NULL,
    engine_key TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    style_key TEXT NOT NULL,
    render_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (page_hash, engine_key, target_lang, style_key)
);

CREATE INDEX IF NOT EXISTS idx_ai_page_translation_updated
    ON ai_page_translation_cache(updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_manga_glossary (
    manga_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    term_src TEXT NOT NULL,
    term_dst TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (manga_id, term_src)
);

CREATE INDEX IF NOT EXISTS idx_ai_manga_glossary_manga
    ON ai_manga_glossary(manga_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_manga_prefs (
    manga_id INTEGER PRIMARY KEY REFERENCES manga(id) ON DELETE CASCADE,
    source_lang TEXT NOT NULL DEFAULT 'auto',
    target_lang TEXT,
    reading_direction TEXT NOT NULL DEFAULT 'auto',
    updated_at INTEGER NOT NULL
);
