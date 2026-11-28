//! Scoped API keys (see migration 0016 and `pull_domain::scopes`).

use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct ApiKey {
    pub id: String,
    pub name: String,
    /// Space-separated, normalized.
    pub scopes: String,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

impl ApiKey {
    pub fn has(&self, scope: &str) -> bool {
        pull_domain::scopes::has(&self.scopes, scope)
    }
}

const COLS: &str = "id, name, scopes, expires_at, created_at, last_used_at";

impl Store {
    /// A new key; the token is returned once, only its hash kept.
    pub async fn create_api_key(&self, name: &str, scopes: &str, expires_at: Option<i64>) -> Result<(ApiKey, String)> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(pull_domain::Invalid::new("The name is 1 to 60 characters.").into());
        }
        let scopes = pull_domain::scopes::normalize(scopes);
        if scopes.is_empty() {
            return Err(pull_domain::Invalid::new("Tick at least one thing the key may do.").into());
        }
        let id = pull_domain::new_id();
        let token = pull_domain::new_token();
        sqlx::query("INSERT INTO api_keys (id, name, token_hash, scopes, expires_at, created_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(pull_domain::token_hash(&token))
            .bind(&scopes)
            .bind(expires_at)
            .bind(now())
            .execute(&self.pool)
            .await?;
        Ok((self.api_key(&id).await?, token))
    }

    pub async fn api_key(&self, id: &str) -> Result<ApiKey> {
        sqlx::query_as::<_, ApiKey>(q!("SELECT {COLS} FROM api_keys WHERE id = ? AND revoked_at IS NULL")).bind(id).fetch_optional(&self.pool).await?.ok_or(Error::NotFound)
    }

    /// Live keys, newest first.
    pub async fn api_keys(&self) -> Result<Vec<ApiKey>> {
        Ok(sqlx::query_as::<_, ApiKey>(q!("SELECT {COLS} FROM api_keys WHERE revoked_at IS NULL ORDER BY created_at DESC")).fetch_all(&self.pool).await?)
    }

    pub async fn revoke_api_key(&self, id: &str) -> Result<()> {
        sqlx::query("UPDATE api_keys SET revoked_at = ? WHERE id = ?").bind(now()).bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// The live, unexpired key for this token (marked used).
    pub async fn api_key_by_token(&self, token: &str) -> Result<Option<ApiKey>> {
        let k = sqlx::query_as::<_, ApiKey>(q!("SELECT {COLS} FROM api_keys WHERE token_hash = ? AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > ?)"))
            .bind(pull_domain::token_hash(token))
            .bind(now())
            .fetch_optional(&self.pool)
            .await?;
        if let Some(k) = &k {
            sqlx::query("UPDATE api_keys SET last_used_at = ? WHERE id = ?").bind(now()).bind(&k.id).execute(&self.pool).await?;
        }
        Ok(k)
    }
}

/// A connector (claude.ai and the like): the device its OAuth sign-in made,
/// the client's name and the scopes of its latest token.
#[derive(Debug, Clone, FromRow)]
pub struct Connector {
    pub id: String,
    pub name: String,
    pub client: String,
    pub created_at: i64,
    pub last_seen_at: Option<i64>,
    pub scopes: Option<String>,
}

impl Store {
    pub async fn connectors(&self) -> Result<Vec<Connector>> {
        Ok(sqlx::query_as::<_, Connector>(
            "SELECT d.id, d.name, c.name AS client, d.created_at, d.last_seen_at,
               (SELECT t.scope FROM oauth_tokens t WHERE t.device_id = d.id ORDER BY t.created_at DESC LIMIT 1) AS scopes
             FROM devices d JOIN oauth_clients c ON c.device_id = d.id
             WHERE d.kind = 'agent' AND d.revoked_at IS NULL
             ORDER BY d.created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?)
    }
}
