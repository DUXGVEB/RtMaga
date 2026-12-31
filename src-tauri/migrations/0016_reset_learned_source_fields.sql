-- Migration 0016: Reset learned source fields to neutral defaults without hardcoded legacy literals (A9).
-- Keeps a temporary rollback copy in `saved_source_learned_backup` (never exported) until cleanup.

CREATE TABLE IF NOT EXISTS saved_source_learned_backup (
    source_id INTEGER PRIMARY KEY,
    source_key TEXT NOT NULL,
    source_kind TEXT NOT NULL,
    parser_ref TEXT,
    search_template TEXT,
    filter_schema_json TEXT
);

INSERT OR IGNORE INTO saved_source_learned_backup
    (source_id, source_key, source_kind, parser_ref, search_template, filter_schema_json)
SELECT id, source_key, source_kind, parser_ref, search_template, filter_schema_json
FROM saved_source;

UPDATE saved_source
SET source_kind = 'unknown',
    parser_ref = NULL,
    search_template = NULL,
    filter_schema_json = NULL;

DELETE FROM site_filter_cache;
