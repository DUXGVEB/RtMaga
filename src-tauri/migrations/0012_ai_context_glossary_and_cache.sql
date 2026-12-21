-- v4.1.0: Series AI context, character glossary, Tier 2 OCR cache, and Tier 3 translation cache.

CREATE TABLE IF NOT EXISTS series_ai_context (
    series_id INTEGER PRIMARY KEY REFERENCES manga(id) ON DELETE CASCADE,
    main_context TEXT NOT NULL DEFAULT '',
    context_locked INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS series_glossary (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    series_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    chap_id TEXT NOT NULL DEFAULT '',
    char_id TEXT NOT NULL,
    raw_name TEXT NOT NULL DEFAULT '',
    translated_name TEXT NOT NULL DEFAULT '',
    pronouns TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    approved INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0,
    UNIQUE(series_id, char_id)
);

CREATE INDEX IF NOT EXISTS idx_series_glossary_series
    ON series_glossary(series_id, approved, updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_ocr_cache (
    chapter_id TEXT NOT NULL,
    page_index INTEGER NOT NULL,
    image_hash TEXT NOT NULL,
    image_width INTEGER NOT NULL DEFAULT 0,
    image_height INTEGER NOT NULL DEFAULT 0,
    bubbles_json TEXT NOT NULL DEFAULT '[]',
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (chapter_id, page_index)
);

CREATE INDEX IF NOT EXISTS idx_ai_ocr_cache_hash
    ON ai_ocr_cache(image_hash);

CREATE TABLE IF NOT EXISTS ai_translation_cache (
    page_hash TEXT NOT NULL,
    engine_id TEXT NOT NULL,
    context_hash TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    result_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (page_hash, engine_id, context_hash, target_lang)
);

CREATE INDEX IF NOT EXISTS idx_ai_translation_cache_updated
    ON ai_translation_cache(updated_at DESC);
