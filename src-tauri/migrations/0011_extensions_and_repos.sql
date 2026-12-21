-- Unified brand-agnostic extension repositories and installed extension metadata.

CREATE TABLE IF NOT EXISTS extension_repos (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    repo_url TEXT NOT NULL UNIQUE,
    format_family TEXT NOT NULL,
    etag TEXT,
    last_synced_at INTEGER,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    index_json TEXT
);

CREATE INDEX IF NOT EXISTS idx_extension_repos_created
    ON extension_repos(created_at DESC, id DESC);

CREATE TABLE IF NOT EXISTS installed_extensions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    repo_id INTEGER REFERENCES extension_repos(id) ON DELETE SET NULL,
    name TEXT NOT NULL,
    version TEXT NOT NULL,
    language TEXT NOT NULL DEFAULT 'all',
    source_url TEXT,
    package_path TEXT,
    runtime_kind TEXT NOT NULL,
    manifest_json TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    installed_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_installed_extensions_repo
    ON installed_extensions(repo_id);

CREATE INDEX IF NOT EXISTS idx_installed_extensions_installed
    ON installed_extensions(installed_at DESC, id DESC);
