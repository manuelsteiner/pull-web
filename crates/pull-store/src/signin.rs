//! Passkeys and OIDC identities of the owner.

use sqlx::FromRow;

use crate::{Error, Result, Store, now};

#[derive(Debug, Clone, FromRow)]
pub struct PasskeyRow {
    pub id: String,
    pub name: String,
    /// webauthn-rs `Passkey` as JSON.
    pub credential: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone, FromRow)]
pub struct OidcIdentity {
    pub issuer: String,
    pub subject: String,
    pub name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

impl Store {
    pub async fn passkeys(&self) -> Result<Vec<PasskeyRow>> {
        Ok(sqlx::query_as::<_, PasskeyRow>("SELECT id, name, credential, created_at, last_used_at FROM passkeys ORDER BY created_at").fetch_all(&self.pool).await?)
    }

    pub async fn add_passkey(&self, id: &str, name: &str, credential: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(pull_domain::Invalid::new("Name it with 1 to 60 characters.").into());
        }
        sqlx::query("INSERT INTO passkeys (id, name, credential, created_at) VALUES (?, ?, ?, ?)")
            .bind(id)
            .bind(name)
            .bind(credential)
            .bind(now())
            .execute(&self.pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(d) if d.is_unique_violation() => Error::Conflict("That passkey is already added.".into()),
                e => e.into(),
            })?;
        Ok(())
    }

    /// After a sign-in: the updated counter/backup state, and when.
    pub async fn used_passkey(&self, id: &str, credential: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE passkeys SET last_used_at = ?, credential = COALESCE(?, credential) WHERE id = ?")
            .bind(now())
            .bind(credential)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn delete_passkey(&self, id: &str) -> Result<()> {
        let res = sqlx::query("DELETE FROM passkeys WHERE id = ?").bind(id).execute(&self.pool).await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound);
        }
        Ok(())
    }

    pub async fn oidc_identities(&self) -> Result<Vec<OidcIdentity>> {
        Ok(sqlx::query_as::<_, OidcIdentity>("SELECT issuer, subject, name, created_at, last_used_at FROM oidc_identities ORDER BY created_at").fetch_all(&self.pool).await?)
    }

    /// Whether this identity may sign in; marks it used.
    pub async fn use_oidc_identity(&self, issuer: &str, subject: &str) -> Result<bool> {
        let res = sqlx::query("UPDATE oidc_identities SET last_used_at = ? WHERE issuer = ? AND subject = ?").bind(now()).bind(issuer).bind(subject).execute(&self.pool).await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn link_oidc_identity(&self, issuer: &str, subject: &str, name: &str) -> Result<()> {
        sqlx::query("INSERT INTO oidc_identities (issuer, subject, name, created_at) VALUES (?, ?, ?, ?) ON CONFLICT (issuer, subject) DO UPDATE SET name = excluded.name")
            .bind(issuer)
            .bind(subject)
            .bind(name)
            .bind(now())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn unlink_oidc_identity(&self, issuer: &str, subject: &str) -> Result<()> {
        sqlx::query("DELETE FROM oidc_identities WHERE issuer = ? AND subject = ?").bind(issuer).bind(subject).execute(&self.pool).await?;
        Ok(())
    }
}
