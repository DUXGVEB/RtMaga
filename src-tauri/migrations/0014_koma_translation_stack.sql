-- v4.1.2-beta.3: Koma Studio glossary metadata (category, aliases, never_translate) & compact chapter memory.

ALTER TABLE series_glossary ADD COLUMN category TEXT NOT NULL DEFAULT 'Person';
ALTER TABLE series_glossary ADD COLUMN aliases_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE series_glossary ADD COLUMN never_translate INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS ai_chapter_memory (
    series_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    chapter_id TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    token_count INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (series_id, chapter_id)
);
