-- Migration 0022: User-marked fallback sources and lazy content-signal mirror suggestions (A11, 12.5).
-- `source_fallback` stores explicit user-selected fallback choices and is included in `.rtmaga` backup.
-- `mirror_suggestion` stores computed suggestions awaiting user confirmation and is excluded from backup/sync.

CREATE TABLE IF NOT EXISTS source_fallback (
    source_key          TEXT NOT NULL,
    fallback_source_key TEXT NOT NULL,
    created_at          INTEGER NOT NULL,
    PRIMARY KEY (source_key, fallback_source_key)
);

CREATE INDEX IF NOT EXISTS idx_source_fallback_primary ON source_fallback (source_key);

CREATE TABLE IF NOT EXISTS mirror_suggestion (
    source_a     TEXT NOT NULL,
    source_b     TEXT NOT NULL,
    score        REAL NOT NULL,
    signals_json TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'pending',
    updated_at   INTEGER NOT NULL,
    PRIMARY KEY (source_a, source_b)
);

CREATE INDEX IF NOT EXISTS idx_mirror_suggestion_status ON mirror_suggestion (status, score DESC);
