ALTER TABLE manga ADD COLUMN update_adapter TEXT;
ALTER TABLE manga ADD COLUMN update_sort_dir TEXT;
ALTER TABLE manga ADD COLUMN update_etag TEXT;
ALTER TABLE manga ADD COLUMN update_last_modified TEXT;
ALTER TABLE manga ADD COLUMN last_new_chapter_at INTEGER;

ALTER TABLE notification ADD COLUMN priority INTEGER NOT NULL DEFAULT 0;
ALTER TABLE notification ADD COLUMN detail_json TEXT;

CREATE INDEX IF NOT EXISTS idx_notification_priority_created
    ON notification(priority DESC, read ASC, created_at DESC, id DESC);
