-- Domain-agnostic self-learning & self-healing SiteProfile persistence.
-- Dual-keyed by host (PRIMARY KEY) and dom_skeleton_hash (+ detail/chapter hashes)
-- for automatic mirror domain inheritance (e.g. a.com -> a.net).
-- Existing manga.site and saved_source columns remain untouched for backward compatibility.

CREATE TABLE IF NOT EXISTS site_profiles (
    host                    TEXT PRIMARY KEY,
    dom_skeleton_hash       TEXT,
    detail_skeleton_hash    TEXT,
    chapter_skeleton_hash   TEXT,
    inherited_from_host     TEXT,
    strategy                TEXT NOT NULL DEFAULT 'html',
    selectors_json          TEXT NOT NULL DEFAULT '{}',
    lazy_attrs_json         TEXT NOT NULL DEFAULT '[]',
    headers_json            TEXT NOT NULL DEFAULT '{}',
    referer_policy          TEXT NOT NULL DEFAULT 'page_url',
    custom_referer          TEXT,
    api_template            TEXT,
    search_url_template     TEXT,
    catalog_api_template    TEXT,
    confidence              REAL NOT NULL DEFAULT 0.0,
    max_in_flight           INTEGER NOT NULL DEFAULT 8,
    stale                   INTEGER NOT NULL DEFAULT 0,
    stale_reason            TEXT,
    relearn_attempts        INTEGER NOT NULL DEFAULT 0,
    last_relearn_at         INTEGER,
    cooldown_until          INTEGER NOT NULL DEFAULT 0,
    consecutive_failures    INTEGER NOT NULL DEFAULT 0,
    last_http_status        INTEGER,
    created_at              INTEGER NOT NULL,
    updated_at              INTEGER NOT NULL,
    last_used_at            INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_site_profiles_dom_skeleton
    ON site_profiles(dom_skeleton_hash)
    WHERE dom_skeleton_hash IS NOT NULL AND stale = 0;

CREATE INDEX IF NOT EXISTS idx_site_profiles_detail_skeleton
    ON site_profiles(detail_skeleton_hash)
    WHERE detail_skeleton_hash IS NOT NULL AND stale = 0;

CREATE INDEX IF NOT EXISTS idx_site_profiles_chapter_skeleton
    ON site_profiles(chapter_skeleton_hash)
    WHERE chapter_skeleton_hash IS NOT NULL AND stale = 0;

CREATE INDEX IF NOT EXISTS idx_site_profiles_last_used
    ON site_profiles(last_used_at DESC);
