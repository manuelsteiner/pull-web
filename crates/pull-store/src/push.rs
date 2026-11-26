//! Web Push subscriptions.

use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct PushSubscription {
    pub id: String,
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
    pub name: String,
    pub created_at: i64,
    pub last_sent_at: Option<i64>,
    pub failures: i64,
}

const COLS: &str = "id, endpoint, p256dh, auth, name, created_at, last_sent_at, failures";

impl Store {
    /// Add or refresh a subscription (same endpoint: new keys, same row).
    pub async fn upsert_push(&self, endpoint: &str, p256dh: &str, auth: &str, name: &str) -> Result<PushSubscription> {
        sqlx::query(
            "INSERT INTO push_subscriptions (id, endpoint, p256dh, auth, name, created_at) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (endpoint) DO UPDATE SET p256dh = excluded.p256dh, auth = excluded.auth, name = excluded.name, failures = 0",
        )
        .bind(pull_domain::new_id())
        .bind(endpoint)
        .bind(p256dh)
        .bind(auth)
        .bind(name)
        .bind(now())
        .execute(&self.pool)
        .await?;
        sqlx::query_as::<_, PushSubscription>(q!("SELECT {COLS} FROM push_subscriptions WHERE endpoint = ?")).bind(endpoint).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    pub async fn push_subscriptions(&self) -> Result<Vec<PushSubscription>> {
        Ok(sqlx::query_as::<_, PushSubscription>(q!("SELECT {COLS} FROM push_subscriptions ORDER BY created_at")).fetch_all(&self.pool).await?)
    }

    pub async fn delete_push(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM push_subscriptions WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn delete_push_endpoint(&self, endpoint: &str) -> Result<()> {
        sqlx::query("DELETE FROM push_subscriptions WHERE endpoint = ?").bind(endpoint).execute(&self.pool).await?;
        Ok(())
    }

    /// Record a send: ok resets the failure count, else it counts up.
    pub async fn push_sent(&self, id: &str, ok: bool) -> Result<()> {
        if ok {
            sqlx::query("UPDATE push_subscriptions SET last_sent_at = ?, failures = 0 WHERE id = ?").bind(now()).bind(id).execute(&self.pool).await?;
        } else {
            sqlx::query("UPDATE push_subscriptions SET failures = failures + 1 WHERE id = ?").bind(id).execute(&self.pool).await?;
        }
        Ok(())
    }
}
