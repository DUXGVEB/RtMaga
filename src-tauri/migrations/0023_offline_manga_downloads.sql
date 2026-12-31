ALTER TABLE manga ADD COLUMN local_dir TEXT;
ALTER TABLE manga ADD COLUMN download_status TEXT NOT NULL DEFAULT 'none';
ALTER TABLE chapter ADD COLUMN local_dir TEXT;
ALTER TABLE chapter ADD COLUMN download_status TEXT NOT NULL DEFAULT 'pending';
ALTER TABLE chapter ADD COLUMN page_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chapter ADD COLUMN download_error TEXT;
