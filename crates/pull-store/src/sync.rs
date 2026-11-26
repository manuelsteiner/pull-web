//! Pairing codes and the change feed.

use pull_domain::token_hash;
use sqlx::FromRow;

use crate::{Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct Change {
    pub seq: i64,
    pub entity: String,
    pub entity_id: String,
    pub op: String,
    pub device_id: Option<String>,
    pub at: i64,
}

impl Store {
    pub async fn add_pairing_code(&self, code: &str, expires_at: i64) -> Result<()> {
        sqlx::query("DELETE FROM pairing_codes WHERE expires_at <= ?").bind(now()).execute(&self.pool).await?;
        sqlx::query("INSERT INTO pairing_codes (code_hash, expires_at) VALUES (?, ?)").bind(token_hash(code)).bind(expires_at).execute(&self.pool).await?;
        Ok(())
    }

    /// Use a pairing code: true once, while it is valid.
    pub async fn use_pairing_code(&self, code: &str) -> Result<bool> {
        let t = now();
        let res = sqlx::query("UPDATE pairing_codes SET used_at = ? WHERE code_hash = ? AND used_at IS NULL AND expires_at > ?")
            .bind(t)
            .bind(token_hash(code))
            .bind(t)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// Whether a code was used (the web polls this to say "Paired").
    pub async fn pairing_code_used(&self, code: &str) -> Result<bool> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM pairing_codes WHERE code_hash = ? AND used_at IS NOT NULL")
            .bind(token_hash(code))
            .fetch_one(&self.pool)
            .await?
            > 0)
    }

    /// Changes after `since`, oldest first; the latest per entity only.
    pub async fn changes_since(&self, since: i64, limit: i64) -> Result<Vec<Change>> {
        Ok(sqlx::query_as::<_, Change>(
            "SELECT c.seq, c.entity, c.entity_id, c.op, c.device_id, c.at FROM changes c
             WHERE c.seq > ? AND c.seq = (SELECT MAX(seq) FROM changes d WHERE d.entity = c.entity AND d.entity_id = c.entity_id)
             ORDER BY c.seq LIMIT ?",
        )
        .bind(since)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn last_change_seq(&self) -> Result<i64> {
        Ok(sqlx::query_scalar::<_, Option<i64>>("SELECT MAX(seq) FROM changes").fetch_one(&self.pool).await?.unwrap_or(0))
    }
}
