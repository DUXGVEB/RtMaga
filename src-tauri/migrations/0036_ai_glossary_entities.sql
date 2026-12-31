CREATE TABLE IF NOT EXISTS ai_manga_glossary_v2 (
    manga_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    term_src TEXT NOT NULL,
    term_dst TEXT,
    aliases_json TEXT NOT NULL DEFAULT '[]',
    reading TEXT,
    entity_type TEXT NOT NULL DEFAULT 'character',
    locked INTEGER NOT NULL DEFAULT 0,
    user_edited INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (manga_id, term_src)
);

INSERT OR IGNORE INTO ai_manga_glossary_v2 (
    manga_id,
    term_src,
    term_dst,
    aliases_json,
    reading,
    entity_type,
    locked,
    user_edited,
    updated_at
)
SELECT
    manga_id,
    term_src,
    CASE WHEN TRIM(term_dst) = '' THEN NULL ELSE term_dst END,
    '[]',
    NULL,
    'character',
    0,
    1,
    updated_at
FROM ai_manga_glossary;

DROP TABLE ai_manga_glossary;
ALTER TABLE ai_manga_glossary_v2 RENAME TO ai_manga_glossary;

CREATE INDEX IF NOT EXISTS idx_ai_manga_glossary_manga
    ON ai_manga_glossary(manga_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_manga_glossary_deleted (
    manga_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    term_src TEXT NOT NULL,
    deleted_at INTEGER NOT NULL,
    PRIMARY KEY (manga_id, term_src)
);
