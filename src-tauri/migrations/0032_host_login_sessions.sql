CREATE TABLE IF NOT EXISTS host_login_sessions (
    domain TEXT PRIMARY KEY NOT NULL,
    user_agent TEXT NOT NULL,
    cookies_json TEXT NOT NULL,
    auth_token TEXT,
    updated_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_host_login_sessions_expires_at
    ON host_login_sessions(expires_at);
