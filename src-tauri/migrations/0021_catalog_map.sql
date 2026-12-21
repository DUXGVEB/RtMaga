-- Migration 0021: Backend-only learned catalog map (P7.3, R10, A1).
-- Stores discovered entry points, pagination templates, taxonomy templates, and effective filter
-- controls as an opaque BLOB. Strictly excluded from `.rtmaga` export, LAN sync, and IPC.

CREATE TABLE IF NOT EXISTS catalog_map (
    domain           TEXT PRIMARY KEY,
    map_blob         BLOB NOT NULL,
    pipeline_version INTEGER NOT NULL DEFAULT 1,
    updated_at       INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_catalog_map_updated ON catalog_map (updated_at);
