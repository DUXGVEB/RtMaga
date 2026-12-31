CREATE TABLE IF NOT EXISTS manga_pinned_engines (
    manga_id INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('manga', 'chapter')),
    stopped_engine TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (manga_id, kind)
);
