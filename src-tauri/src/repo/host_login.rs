use std::fmt;

use mangacore::{
    HostAuthSession, HostAuthSessionSummary, ScopedCookieEntry, normalize_auth_domain,
    sanitize_storage_token,
};
use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

#[derive(Clone, FromRow)]
struct HostLoginSessionRow {
    domain: String,
    user_agent: String,
    cookies_json: String,
    auth_token: Option<String>,
    updated_at: i64,
    expires_at: i64,
}

impl fmt::Debug for HostLoginSessionRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostLoginSessionRow")
            .field("domain", &self.domain)
            .field("has_auth_token", &self.auth_token.is_some())
            .field("updated_at", &self.updated_at)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl Database {
    pub(crate) async fn load_active_host_login_sessions(
        &self,
    ) -> Result<Vec<HostAuthSession>, AppError> {
        let now = now_unix_secs();
        let _ = sqlx::query("DELETE FROM host_login_sessions WHERE expires_at <= ?")
            .bind(now)
            .execute(self.pool())
            .await;

        let rows = sqlx::query_as::<_, HostLoginSessionRow>(
            "SELECT domain, user_agent, cookies_json, auth_token, updated_at, expires_at
             FROM host_login_sessions
             WHERE expires_at > ?
             ORDER BY updated_at DESC",
        )
        .bind(now)
        .fetch_all(self.pool())
        .await?;

        let mut sessions = Vec::with_capacity(rows.len());
        for row in rows {
            let cookies: Vec<ScopedCookieEntry> =
                serde_json::from_str(&row.cookies_json).unwrap_or_default();
            let auth_token = sanitize_storage_token(row.auth_token.as_deref());
            if cookies.is_empty() && auth_token.is_none() {
                continue;
            }
            sessions.push(HostAuthSession {
                domain: normalize_auth_domain(&row.domain),
                user_agent: row.user_agent,
                cookies,
                auth_token,
                updated_at: u64::try_from(row.updated_at.max(0)).unwrap_or(0),
                expires_at: u64::try_from(row.expires_at.max(0)).unwrap_or(0),
            });
        }
        Ok(sessions)
    }

    pub(crate) async fn upsert_host_login_session(
        &self,
        session: &HostAuthSession,
    ) -> Result<(), AppError> {
        let domain = normalize_auth_domain(&session.domain);
        if domain.is_empty() {
            return Ok(());
        }
        let clean_token = sanitize_storage_token(session.auth_token.as_deref());
        if session.cookies.is_empty() && clean_token.is_none() {
            return Ok(());
        }
        let cookies_json = serde_json::to_string(&session.cookies).map_err(|e| AppError::Db {
            message: format!("failed to serialize login cookies: {e}"),
        })?;
        let updated_at = i64::try_from(session.updated_at).unwrap_or_else(|_| now_unix_secs());
        let expires_at = i64::try_from(session.expires_at).unwrap_or(i64::MAX);

        sqlx::query(
            "INSERT INTO host_login_sessions (domain, user_agent, cookies_json, auth_token, updated_at, expires_at)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT(domain) DO UPDATE SET
                user_agent = excluded.user_agent,
                cookies_json = excluded.cookies_json,
                auth_token = excluded.auth_token,
                updated_at = excluded.updated_at,
                expires_at = excluded.expires_at",
        )
        .bind(&domain)
        .bind(session.user_agent.trim())
        .bind(&cookies_json)
        .bind(clean_token.as_deref())
        .bind(updated_at)
        .bind(expires_at)
        .execute(self.pool())
        .await?;
        Ok(())
    }

    pub(crate) async fn list_host_login_domains(
        &self,
    ) -> Result<Vec<HostAuthSessionSummary>, AppError> {
        let now = now_unix_secs();
        let _ = sqlx::query("DELETE FROM host_login_sessions WHERE expires_at <= ?")
            .bind(now)
            .execute(self.pool())
            .await;

        let rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT domain, updated_at
             FROM host_login_sessions
             WHERE expires_at > ?
             ORDER BY updated_at DESC, domain ASC",
        )
        .bind(now)
        .fetch_all(self.pool())
        .await?;

        Ok(rows
            .into_iter()
            .map(|(domain, updated_at)| HostAuthSessionSummary {
                domain,
                updated_at: u64::try_from(updated_at.max(0)).unwrap_or(0),
            })
            .collect())
    }

    pub(crate) async fn delete_host_login_session(
        &self,
        raw_domain: &str,
    ) -> Result<bool, AppError> {
        let domain = normalize_auth_domain(raw_domain);
        if domain.is_empty() {
            return Ok(false);
        }
        let res = sqlx::query("DELETE FROM host_login_sessions WHERE domain = ?")
            .bind(&domain)
            .execute(self.pool())
            .await?;
        let _ = sqlx::query("DELETE FROM host_clearance_cookies WHERE domain = ?")
            .bind(&domain)
            .execute(self.pool())
            .await;
        Ok(res.rows_affected() > 0)
    }

    pub(crate) async fn delete_all_host_login_sessions(&self) -> Result<(), AppError> {
        sqlx::query("DELETE FROM host_login_sessions")
            .execute(self.pool())
            .await?;
        let _ = sqlx::query("DELETE FROM host_clearance_cookies")
            .execute(self.pool())
            .await;
        Ok(())
    }
}
