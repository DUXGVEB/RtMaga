CREATE TABLE IF NOT EXISTS extraction_job (
    job_id TEXT PRIMARY KEY,
    chapter_key TEXT NOT NULL,
    manga_id INTEGER NOT NULL,
    chapter_url TEXT NOT NULL,
    manga_title TEXT NOT NULL,
    chapter_name TEXT NOT NULL,
    kind TEXT NOT NULL,
    state TEXT NOT NULL,
    is_canvas INTEGER NOT NULL DEFAULT 0,
    pages_saved INTEGER NOT NULL DEFAULT 0,
    pages_total INTEGER,
    notify_on_done INTEGER NOT NULL DEFAULT 0,
    error_code TEXT,
    status_detail TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_extraction_job_chapter_state
    ON extraction_job(chapter_key, state);

CREATE INDEX IF NOT EXISTS idx_extraction_job_state_created
    ON extraction_job(state, created_at);

ALTER TABLE notification ADD COLUMN kind TEXT NOT NULL DEFAULT 'chapter_update';
ALTER TABLE notification ADD COLUMN chapter_key TEXT;
ALTER TABLE notification ADD COLUMN chapter_name TEXT;
ALTER TABLE notification ADD COLUMN status TEXT NOT NULL DEFAULT 'ready';
ALTER TABLE notification ADD COLUMN error_code TEXT;
ALTER TABLE notification ADD COLUMN can_open_webview INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_notification_chapter_key
    ON notification(chapter_key);
