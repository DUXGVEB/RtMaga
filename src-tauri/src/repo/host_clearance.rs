use sqlx::FromRow;

use crate::error::AppError;
use crate::repo::{Database, now_unix_secs};

#[derive(Debug, Clone, FromRow)]
pub(crate) struct HostClearanceCookieRow {
    pub domain: String,
    pub user_agent: String,
    pub cookies_header: String,
    pub expires_at: i64,
}

impl Database {
    pub(crate) async fn load_active_host_clearance_cookies(
        &self,
    ) -> Result<Vec<HostClearanceCookieRow>, AppError> {
        let now = now_unix_secs();
        let _ = sqlx::query("DELETE FROM host_clearance_cookies WHERE expires_at <= ?")
            .bind(now)
            .execute(self.pool())
            .await;

        sqlx::query_as::<_, HostClearanceCookieRow>(
            "SELECT domain, user_agent, cookies_header, expires_at
             FROM host_clearance_cookies
             WHERE expires_at > ?
             ORDER BY updated_at DESC",
        )
        .bind(now)
        .fetch_all(self.pool())
        .await
        .map_err(AppError::from)
    }

    pub(crate) async fn upsert_host_clearance_cookie(
        &self,
        raw_domain: &str,
        user_agent: &str,
        cookies_header: &str,
        ttl_secs: i64,
    ) -> Result<(), AppError> {
        let domain = mangacore::network_foundation::registrable_domain(raw_domain);
        let clean_cookies = cookies_header.trim();
        if domain.is_empty() || clean_cookies.is_empty() || clean_cookies.contains(['\r', '\n']) {
            return Ok(());
        }
        let clean_ua = user_agent.trim();
        let now = now_unix_secs();
        let expires_at = now.saturating_add(ttl_secs.clamp(60, 86_400));
        sqlx::query(
            "INSERT INTO host_clearance_cookies (domain, user_agent, cookies_header, updated_at, expires_at)
             VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(domain) DO UPDATE SET
                user_agent = excluded.user_agent,
                cookies_header = excluded.cookies_header,
                updated_at = excluded.updated_at,
                expires_at = excluded.expires_at",
        )
        .bind(&domain)
        .bind(clean_ua)
        .bind(clean_cookies)
        .bind(now)
        .bind(expires_at)
        .execute(self.pool())
        .await?;
        Ok(())
    }
}
