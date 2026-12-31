-- Migration 0019: Dedicated R11 FailureReport storage (max 8 KiB/report, 200 reports / 2 MiB cap).
-- Strictly excluded from .rtmaga backups, Android Auto Backup, LAN sync, and automatic telemetry.

CREATE TABLE IF NOT EXISTS failure_report (
    id               TEXT PRIMARY KEY,
    created_at       INTEGER NOT NULL,
    reason_code      TEXT NOT NULL,
    url_kind         TEXT NOT NULL,
    render_kind      TEXT NOT NULL,
    url_masked       TEXT NOT NULL,
    payload_json     TEXT NOT NULL,
    byte_size        INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_failure_report_created
    ON failure_report (created_at DESC);
