use crate::{Result, Store, now};

impl Store {
    /// The owner's username and password hash, if set up.
    pub async fn owner(&self) -> Result<Option<(String, Option<String>)>> {
        Ok(sqlx::query_as::<_, (String, Option<String>)>("SELECT username, password_hash FROM owner WHERE id = 1").fetch_optional(&self.pool).await?)
    }

    pub async fn set_owner(&self, username: &str, password_hash: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO owner (id, username, password_hash, created_at) VALUES (1, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET username = excluded.username, password_hash = excluded.password_hash",
        )
        .bind(username)
        .bind(password_hash)
        .bind(now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn create_session(&self, token_hash: &str, method: &str, expires_at: i64, user_agent: &str) -> Result<()> {
        sqlx::query("INSERT INTO sessions (token_hash, method, created_at, expires_at, user_agent) VALUES (?, ?, ?, ?, ?)")
            .bind(token_hash)
            .bind(method)
            .bind(now())
            .bind(expires_at)
            .bind(user_agent)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn session_valid(&self, token_hash: &str) -> Result<bool> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM sessions WHERE token_hash = ? AND expires_at > ?")
            .bind(token_hash)
            .bind(now())
            .fetch_one(&self.pool)
            .await?
            > 0)
    }

    pub async fn delete_session(&self, token_hash: &str) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?").bind(token_hash).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn purge_sessions(&self) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE expires_at <= ?").bind(now()).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = ?").bind(key).fetch_optional(&self.pool).await?)
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        sqlx::query("INSERT INTO settings (key, value, updated_at) VALUES (?, ?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at")
            .bind(key)
            .bind(value)
            .bind(now())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_setting(&self, key: &str) -> Result<()> {
        sqlx::query("DELETE FROM settings WHERE key = ?").bind(key).execute(&self.pool).await?;
        Ok(())
    }

    /// Signed-in browsers, newest first: (token hash, method, created, expires, user agent).
    pub async fn sessions(&self) -> Result<Vec<(String, String, i64, i64, String)>> {
        Ok(sqlx::query_as("SELECT token_hash, method, created_at, expires_at, user_agent FROM sessions WHERE expires_at > ? ORDER BY created_at DESC")
            .bind(now())
            .fetch_all(&self.pool)
            .await?)
    }

    pub async fn delete_other_sessions(&self, keep: &str) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE token_hash != ?").bind(keep).execute(&self.pool).await?;
        Ok(())
    }
}
