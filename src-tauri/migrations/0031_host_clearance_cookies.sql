CREATE TABLE IF NOT EXISTS host_clearance_cookies (
    domain TEXT PRIMARY KEY,
    user_agent TEXT NOT NULL,
    cookies_header TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_host_clearance_cookies_expires
    ON host_clearance_cookies(expires_at);
