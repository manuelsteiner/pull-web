//! Owner sign-in: username + password (argon2id). Passkeys and OIDC come later.

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};

use crate::{Error, Pull, Result};

pub fn hash_password(password: &str) -> Result<String> {
    if password.chars().count() < 8 {
        return Err(Error::Invalid("The password needs at least 8 characters.".into()));
    }
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(password.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| Error::Internal(e.to_string()))
}

impl Pull {
    pub async fn owner_exists(&self) -> Result<bool> {
        Ok(self.store().owner().await?.is_some())
    }

    pub async fn set_owner(&self, username: &str, password: &str) -> Result<()> {
        let username = username.trim();
        if username.is_empty() {
            return Err(Error::Invalid("A username is required.".into()));
        }
        let hash = hash_password(password)?;
        Ok(self.store().set_owner(username, &hash).await?)
    }

    /// Check a username and password against the owner.
    pub async fn check_password(&self, username: &str, password: &str) -> Result<()> {
        let Some((user, Some(hash))) = self.store().owner().await? else { return Err(Error::Unauthorized) };
        let parsed = PasswordHash::new(&hash).map_err(|e| Error::Internal(e.to_string()))?;
        let ok = Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok();
        if ok && user == username.trim() { Ok(()) } else { Err(Error::Unauthorized) }
    }

    pub async fn start_session(&self, token_hash: &str, expires_at: i64, user_agent: &str) -> Result<()> {
        Ok(self.store().create_session(token_hash, "password", expires_at, user_agent).await?)
    }

    pub async fn session_valid(&self, token_hash: &str) -> Result<bool> {
        Ok(self.store().session_valid(token_hash).await?)
    }

    pub async fn end_session(&self, token_hash: &str) -> Result<()> {
        Ok(self.store().delete_session(token_hash).await?)
    }

    pub async fn owner_name(&self) -> Result<String> {
        Ok(self.store().owner().await?.map(|o| o.0).unwrap_or_default())
    }

    /// Change the password after checking the current one; signs out other sessions.
    pub async fn change_password(&self, current: &str, new: &str, keep_session: &str) -> Result<()> {
        let user = self.owner_name().await?;
        self.check_password(&user, current).await?;
        self.set_owner(&user, new).await?;
        Ok(self.store().delete_other_sessions(keep_session).await?)
    }
}
