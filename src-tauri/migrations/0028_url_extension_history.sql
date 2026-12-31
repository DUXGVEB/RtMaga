DROP TABLE IF EXISTS installed_extensions;
DROP TABLE IF EXISTS extension_repos;

CREATE TABLE IF NOT EXISTS url_extension_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    label TEXT NOT NULL,
    input_url TEXT NOT NULL UNIQUE,
    resolved_index_url TEXT NOT NULL,
    format_kind TEXT NOT NULL,
    etag TEXT,
    source_count INTEGER NOT NULL DEFAULT 0,
    sources_json TEXT NOT NULL,
    last_fetched_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_url_extension_history_last_fetched
    ON url_extension_history(last_fetched_at DESC, id DESC);
