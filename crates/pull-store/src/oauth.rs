//! OAuth clients, codes and tokens (only hashes are stored).

use pull_domain::{new_token, token_hash};
use sqlx::FromRow;

use crate::{Device, DeviceKind, Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct OAuthClient {
    pub id: String,
    pub name: String,
    /// JSON array of strings.
    pub redirect_uris: String,
    pub secret_hash: Option<String>,
    pub metadata_url: i64,
    pub device_id: Option<String>,
    pub created_at: i64,
}

impl OAuthClient {
    pub fn redirect_uris(&self) -> Vec<String> {
        serde_json::from_str(&self.redirect_uris).unwrap_or_default()
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct OAuthCode {
    pub client_id: String,
    pub device_id: String,
    pub redirect_uri: String,
    pub challenge: String,
    pub resource: String,
    pub scope: String,
    pub expires_at: i64,
}

/// What an access or refresh token stands for.
#[derive(Debug, Clone, FromRow)]
pub struct OAuthGrant {
    pub client_id: String,
    pub device_id: String,
    pub resource: String,
    pub scope: String,
    pub expires_at: i64,
}

/// A fresh access + refresh token pair.
#[derive(Debug, Clone)]
pub struct TokenPair {
    pub access: String,
    pub refresh: String,
    pub access_expires_in: i64,
    pub scope: String,
}

pub const ACCESS_TTL: i64 = 3600;
pub const REFRESH_TTL: i64 = 30 * 86400;
pub const CODE_TTL: i64 = 120;

const CLIENT_COLS: &str = "id, name, redirect_uris, secret_hash, metadata_url, device_id, created_at";

impl Store {
    /// Register (or, for metadata-document clients, refresh) a client.
    pub async fn upsert_oauth_client(&self, id: &str, name: &str, redirect_uris: &[String], secret: Option<&str>, metadata_url: bool) -> Result<OAuthClient> {
        let uris = serde_json::to_string(redirect_uris).map_err(|e| Error::Conflict(e.to_string()))?;
        sqlx::query(
            "INSERT INTO oauth_clients (id, name, redirect_uris, secret_hash, metadata_url, created_at) VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, redirect_uris = excluded.redirect_uris",
        )
        .bind(id)
        .bind(name)
        .bind(uris)
        .bind(secret.map(token_hash))
        .bind(metadata_url as i64)
        .bind(now())
        .execute(&self.pool)
        .await?;
        self.oauth_client(id).await
    }

    pub async fn oauth_client(&self, id: &str) -> Result<OAuthClient> {
        sqlx::query_as::<_, OAuthClient>(q!("SELECT {CLIENT_COLS} FROM oauth_clients WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }

    /// The agent device for a client, created on first approval (or again
    /// after it was revoked).
    pub async fn oauth_client_device(&self, client: &OAuthClient) -> Result<Device> {
        let client = self.oauth_client(&client.id).await?;
        if let Some(id) = &client.device_id
            && let Ok(d) = self.device(id).await
            && d.revoked_at.is_none()
        {
            return Ok(d);
        }
        let name: String = client.name.chars().take(60).collect();
        let (d, _unused_token) = self.create_device(DeviceKind::Agent, &name).await?;
        sqlx::query("UPDATE oauth_clients SET device_id = ? WHERE id = ?").bind(&d.id).bind(&client.id).execute(&self.pool).await?;
        Ok(d)
    }

    /// A one-time authorization code; returns the code (shown once).
    pub async fn create_oauth_code(&self, c: &OAuthCode) -> Result<String> {
        let code = new_token();
        sqlx::query(
            "INSERT INTO oauth_codes (code_hash, client_id, device_id, redirect_uri, challenge, resource, scope, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(token_hash(&code))
        .bind(&c.client_id)
        .bind(&c.device_id)
        .bind(&c.redirect_uri)
        .bind(&c.challenge)
        .bind(&c.resource)
        .bind(&c.scope)
        .bind(c.expires_at)
        .execute(&self.pool)
        .await?;
        Ok(code)
    }

    /// Take a code: it is deleted whether or not it is still valid.
    pub async fn take_oauth_code(&self, code: &str) -> Result<OAuthCode> {
        sqlx::query_as::<_, OAuthCode>(
            "DELETE FROM oauth_codes WHERE code_hash = ?
             RETURNING client_id, device_id, redirect_uri, challenge, resource, scope, expires_at",
        )
        .bind(token_hash(code))
        .fetch_optional(&self.pool)
        .await?
        .filter(|c| c.expires_at > now())
        .ok_or(Error::NotFound)
    }

    /// Issue an access and a refresh token for a grant.
    pub async fn issue_oauth_tokens(&self, client_id: &str, device_id: &str, resource: &str, scope: &str) -> Result<TokenPair> {
        let access = new_token();
        let refresh = new_token();
        let t = now();
        let mut tx = self.pool.begin().await?;
        for (kind, tok, ttl) in [("access", &access, ACCESS_TTL), ("refresh", &refresh, REFRESH_TTL)] {
            sqlx::query(
                "INSERT INTO oauth_tokens (token_hash, kind, client_id, device_id, resource, scope, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(token_hash(tok))
            .bind(kind)
            .bind(client_id)
            .bind(device_id)
            .bind(resource)
            .bind(scope)
            .bind(t)
            .bind(t + ttl)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(TokenPair { access, refresh, access_expires_in: ACCESS_TTL, scope: scope.to_owned() })
    }

    /// Take a refresh token (rotation: it is deleted, a new pair replaces it).
    pub async fn take_refresh_token(&self, token: &str) -> Result<OAuthGrant> {
        sqlx::query_as::<_, OAuthGrant>(
            "DELETE FROM oauth_tokens WHERE token_hash = ? AND kind = 'refresh'
             RETURNING client_id, device_id, resource, scope, expires_at",
        )
        .bind(token_hash(token))
        .fetch_optional(&self.pool)
        .await?
        .filter(|g| g.expires_at > now())
        .ok_or(Error::NotFound)
    }

    /// The device behind a valid access token for `resource`, unless revoked.
    pub async fn device_by_access_token(&self, token: &str, resource: &str) -> Result<Option<Device>> {
        Ok(sqlx::query_as::<_, Device>(
            "SELECT d.id, d.kind, d.name, d.version, d.created_at, d.last_seen_at, d.revoked_at, d.platform
             FROM oauth_tokens t JOIN devices d ON d.id = t.device_id
             WHERE t.token_hash = ? AND t.kind = 'access' AND t.resource = ? AND t.expires_at > ? AND d.revoked_at IS NULL",
        )
        .bind(token_hash(token))
        .bind(resource)
        .bind(now())
        .fetch_optional(&self.pool)
        .await?)
    }

    /// The scope string of a live access token.
    pub async fn access_token_scope(&self, token: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT scope FROM oauth_tokens WHERE token_hash = ? AND kind = 'access' AND expires_at > ?").bind(token_hash(token)).bind(now()).fetch_optional(&self.pool).await?)
    }

    /// End every OAuth token of a device (on revoke).
    pub async fn delete_oauth_tokens(&self, device_id: &str) -> Result<()> {
        sqlx::query("DELETE FROM oauth_tokens WHERE device_id = ?").bind(device_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Drop expired codes and tokens, and registrations never approved
    /// within a day.
    pub async fn purge_oauth(&self) -> Result<()> {
        let t = now();
        sqlx::query("DELETE FROM oauth_codes WHERE expires_at <= ?").bind(t).execute(&self.pool).await?;
        sqlx::query("DELETE FROM oauth_tokens WHERE expires_at <= ?").bind(t).execute(&self.pool).await?;
        sqlx::query("DELETE FROM oauth_clients WHERE device_id IS NULL AND created_at < ?").bind(t - 86400).execute(&self.pool).await?;
        Ok(())
    }

    /// How many clients registered and not yet approved (a cap against floods).
    pub async fn pending_oauth_clients(&self) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM oauth_clients WHERE device_id IS NULL").fetch_one(&self.pool).await?)
    }
}
