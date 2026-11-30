//! Logs uploaded by hubs (see migration 0014).

use sqlx::FromRow;

use crate::{Result, Store, now};

/// Keep this many per hub, and none older than this.
pub const KEEP: i64 = 20;
pub const KEEP_DAYS: i64 = 14;

#[derive(Debug, Clone, FromRow)]
pub struct HubLog {
    pub id: String,
    pub hub_id: String,
    pub reason: String,
    pub build: Option<i64>,
    pub uptime_ms: Option<i64>,
    pub size: i64,
    pub created_at: i64,
    pub seen_at: Option<i64>,
}

const COLS: &str = "id, hub_id, reason, build, uptime_ms, size, created_at, seen_at";

impl Store {
    pub async fn add_hub_log(&self, hub_id: &str, reason: &str, build: Option<i64>, uptime_ms: Option<i64>, text: &str) -> Result<String> {
        let id = pull_domain::new_id();
        let t = now();
        sqlx::query("INSERT INTO hub_logs (id, hub_id, reason, build, uptime_ms, size, text, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(hub_id)
            .bind(reason)
            .bind(build)
            .bind(uptime_ms)
            .bind(text.len() as i64)
            .bind(text)
            .bind(t)
            .execute(&self.pool)
            .await?;
        // Answered: the button's request is done.
        if reason == "request" {
            sqlx::query("UPDATE hubs SET logs_wanted = NULL WHERE device_id = ?").bind(hub_id).execute(&self.pool).await?;
        }
        sqlx::query(
            "DELETE FROM hub_logs WHERE hub_id = ? AND (created_at < ? OR id NOT IN (SELECT id FROM hub_logs WHERE hub_id = ? ORDER BY created_at DESC, id DESC LIMIT ?))",
        )
        .bind(hub_id)
        .bind(t - KEEP_DAYS * 86400)
        .bind(hub_id)
        .bind(KEEP)
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Newest first.
    pub async fn hub_logs(&self, hub_id: &str) -> Result<Vec<HubLog>> {
        Ok(sqlx::query_as::<_, HubLog>(q!("SELECT {COLS} FROM hub_logs WHERE hub_id = ? ORDER BY created_at DESC, id DESC")).bind(hub_id).fetch_all(&self.pool).await?)
    }

    /// The upload and its text.
    pub async fn hub_log(&self, id: &str) -> Result<Option<(HubLog, String)>> {
        let row = sqlx::query_as::<_, HubLog>(q!("SELECT {COLS} FROM hub_logs WHERE id = ?")).bind(id).fetch_optional(&self.pool).await?;
        let Some(log) = row else { return Ok(None) };
        let text: String = sqlx::query_scalar("SELECT text FROM hub_logs WHERE id = ?").bind(id).fetch_one(&self.pool).await?;
        Ok(Some((log, text)))
    }

    pub async fn mark_hub_log_seen(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE hub_logs SET seen_at = COALESCE(seen_at, ?) WHERE id = ?").bind(now()).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// The newest crash upload nobody has opened yet.
    pub async fn unseen_crash(&self, hub_id: &str) -> Result<Option<HubLog>> {
        Ok(sqlx::query_as::<_, HubLog>(q!("SELECT {COLS} FROM hub_logs WHERE hub_id = ? AND reason = 'crash' AND seen_at IS NULL ORDER BY created_at DESC LIMIT 1"))
            .bind(hub_id)
            .fetch_optional(&self.pool)
            .await?)
    }

    /// Delete one upload of this hub; returns the trash entry (None: no such log).
    pub async fn delete_hub_log(&self, hub_id: &str, id: &str) -> Result<Option<String>> {
        let mut tx = self.pool.begin().await?;
        let rows = crate::trash::snapshot(&mut tx, "hub_logs", "id", id).await?;
        if sqlx::query("DELETE FROM hub_logs WHERE id = ? AND hub_id = ?").bind(id).bind(hub_id).execute(&mut *tx).await?.rows_affected() == 0 {
            return Ok(None);
        }
        let t = Store::put_trash(&mut tx, "rows", "Log", None, None, &serde_json::json!([crate::trash::step("hub_logs", rows)]).to_string(), &[]).await?;
        tx.commit().await?;
        Ok(Some(t))
    }

    /// Delete every upload of this hub; returns how many and the trash entry.
    pub async fn delete_hub_logs(&self, hub_id: &str) -> Result<(u64, String)> {
        let mut tx = self.pool.begin().await?;
        let rows = crate::trash::snapshot(&mut tx, "hub_logs", "hub_id", hub_id).await?;
        let n = sqlx::query("DELETE FROM hub_logs WHERE hub_id = ?").bind(hub_id).execute(&mut *tx).await?.rows_affected();
        let label = if n == 1 { "1 log".to_string() } else { format!("{n} logs") };
        let t = Store::put_trash(&mut tx, "rows", &label, None, None, &serde_json::json!([crate::trash::step("hub_logs", rows)]).to_string(), &[]).await?;
        tx.commit().await?;
        Ok((n, t))
    }

    /// "Get logs": ask the hub at its next state fetch.
    pub async fn want_hub_logs(&self, hub_id: &str, at: Option<i64>) -> Result<()> {
        sqlx::query("UPDATE hubs SET logs_wanted = ? WHERE device_id = ?").bind(at).bind(hub_id).execute(&self.pool).await?;
        Ok(())
    }
}
