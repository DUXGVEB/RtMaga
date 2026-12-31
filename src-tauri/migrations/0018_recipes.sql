-- Migration 0018: Hidden Recipe Store (R10, UP12, Part 15).
-- Stores structural extraction rules and validation probes in BLOB columns (encryption-ready).
-- Excluded from user backups, Android Auto Backup, LAN sync, and Tauri IPC.

CREATE TABLE IF NOT EXISTS recipe (
    id                   TEXT PRIMARY KEY,
    domain               TEXT NOT NULL,
    host_scope           TEXT NOT NULL,
    url_kind             TEXT NOT NULL,
    url_template         TEXT NOT NULL,
    winning_layer        TEXT NOT NULL,
    render_kind          TEXT NOT NULL DEFAULT 'unknown',
    adapter_id           TEXT,
    rules_blob           BLOB NOT NULL,
    probes_blob          BLOB NOT NULL,
    confidence           REAL NOT NULL DEFAULT 0.9,
    sample_count         INTEGER NOT NULL DEFAULT 1,
    created_at           INTEGER NOT NULL,
    last_verified_at     INTEGER NOT NULL,
    consecutive_failures INTEGER NOT NULL DEFAULT 0,
    inherited            INTEGER NOT NULL DEFAULT 0,
    pipeline_version     INTEGER NOT NULL DEFAULT 1
);

CREATE INDEX IF NOT EXISTS idx_recipe_scope_kind
    ON recipe (host_scope, url_kind);

CREATE INDEX IF NOT EXISTS idx_recipe_domain
    ON recipe (domain);

-- Migrate existing method-level rows from site_profiles into domain-default chapter_reader recipes
-- without dropping legacy site_profiles columns (dropped in P11 after soak).
INSERT OR IGNORE INTO recipe (
    id, domain, host_scope, url_kind, url_template, winning_layer, render_kind,
    rules_blob, probes_blob, confidence, sample_count, created_at, last_verified_at,
    consecutive_failures, inherited, pipeline_version
)
SELECT
    'mig_' || host || '_reader',
    host,
    host,
    'chapter_reader',
    '*',
    COALESCE(winning_layer, 'l1_static_html'),
    CASE WHEN strategy = 'tier3_canvas' THEN 'canvas' ELSE 'img' END,
    CAST(
        '{"selectors":' || COALESCE(selectors_json, '{}') ||
        ',"lazyAttrs":' || COALESCE(lazy_attrs_json, '[]') ||
        ',"safeHeaders":' || COALESCE(headers_json, '{}') ||
        ',"signedUrls":' || CASE WHEN has_signed_urls != 0 THEN 'true' ELSE 'false' END || '}'
        AS BLOB
    ),
    CAST('[]' AS BLOB),
    confidence,
    1,
    created_at,
    last_used_at,
    consecutive_failures,
    CASE WHEN inherited_from_host IS NOT NULL THEN 1 ELSE 0 END,
    1
FROM site_profiles
WHERE stale = 0;
