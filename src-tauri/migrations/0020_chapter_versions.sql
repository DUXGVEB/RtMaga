-- Migration 0020: Multi-version chapter variants and user-selected version preference (10.4).

CREATE TABLE IF NOT EXISTS chapter_version (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    manga_id        INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    chapter_key     TEXT NOT NULL,
    url             TEXT NOT NULL,
    label           TEXT NOT NULL,
    scanlation_grp  TEXT,
    language        TEXT,
    published_at    INTEGER,
    UNIQUE(manga_id, url)
);

CREATE INDEX IF NOT EXISTS idx_chapter_version_manga_key
    ON chapter_version (manga_id, chapter_key);

CREATE TABLE IF NOT EXISTS manga_selected_version (
    manga_id        INTEGER NOT NULL REFERENCES manga(id) ON DELETE CASCADE,
    preferred_group TEXT,
    preferred_lang  TEXT,
    updated_at      INTEGER NOT NULL,
    PRIMARY KEY (manga_id)
);
