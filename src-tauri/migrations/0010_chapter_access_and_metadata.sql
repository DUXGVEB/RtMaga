-- Persist chapter access state ('free' | 'wait_free' | 'locked'), wait-free unlock hints,
-- and series/chapter metadata (age_rating, scanlation_group) with backward-compatible defaults.

ALTER TABLE chapter ADD COLUMN access_state TEXT NOT NULL DEFAULT 'free';
ALTER TABLE chapter ADD COLUMN scanlation_group TEXT;
ALTER TABLE chapter ADD COLUMN wait_free_at TEXT;

ALTER TABLE manga ADD COLUMN age_rating TEXT;
ALTER TABLE manga ADD COLUMN scanlation_group TEXT;
