-- Migration 0017: UP11 HTTP validators (ETag / Last-Modified) and UP2.6 domain soft-404 baseline.
-- Strictly technical schema; excluded from user backups and LAN sync.

CREATE TABLE IF NOT EXISTS http_validator (
    url_hash      TEXT PRIMARY KEY,
    domain        TEXT NOT NULL,
    etag          TEXT,
    last_modified TEXT,
    fetched_at    INTEGER NOT NULL,
    max_age_secs  INTEGER,
    ttl_class     TEXT NOT NULL,
    body_ref      TEXT
);

CREATE INDEX IF NOT EXISTS idx_http_validator_domain
    ON http_validator (domain);

ALTER TABLE site_profiles ADD COLUMN baseline_json TEXT;
