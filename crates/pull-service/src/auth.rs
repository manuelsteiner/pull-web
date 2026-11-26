//! Owner sign-in: username + password (argon2id); sessions.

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

/// A signed-in browser.
#[derive(Debug, Clone)]
pub struct Session {
    pub token_hash: String,
    pub method: String,
    pub created_at: i64,
    pub expires_at: i64,
    pub user_agent: String,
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

    /// Check a username and password against the owner. A wrong one costs
    /// a second; after 20 wrong ones in 15 minutes every try is refused
    /// until the window clears (one owner, so this is per server).
    pub async fn check_password(&self, username: &str, password: &str) -> Result<()> {
        let t = crate::now();
        let recent = self.0.failed_logins.lock().map(|mut v| {
            v.retain(|at| t - at < 900);
            v.len()
        });
        if recent.unwrap_or(0) >= 20 {
            tracing::warn!("sign-in: too many wrong passwords, refusing for now");
            return Err(Error::Conflict("Too many wrong tries. Wait a few minutes.".into()));
        }
        let Some((user, Some(hash))) = self.store().owner().await? else { return Err(Error::Unauthorized) };
        let parsed = PasswordHash::new(&hash).map_err(|e| Error::Internal(e.to_string()))?;
        let ok = Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok();
        if ok && user == username.trim() {
            return Ok(());
        }
        if let Ok(mut v) = self.0.failed_logins.lock() {
            v.push(t);
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        Err(Error::Unauthorized)
    }

    /// The phone app signs in with the owner's username and password and
    /// gets its own device token (revocable in Settings, never expires).
    pub async fn sign_in_phone(&self, username: &str, password: &str, name: &str, app_version: Option<&str>) -> Result<(crate::Device, String)> {
        self.check_password(username, password).await?;
        let name = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or("Phone");
        let (d, token) = self.store().create_device(crate::DeviceKind::Phone, name).await?;
        self.store().touch_device(&d.id, app_version).await?;
        Ok((d, token))
    }

    /// Signed-in browsers, newest first.
    pub async fn sessions(&self) -> Result<Vec<Session>> {
        Ok(self
            .store()
            .sessions()
            .await?
            .into_iter()
            .map(|(token_hash, method, created_at, expires_at, user_agent)| Session { token_hash, method, created_at, expires_at, user_agent })
            .collect())
    }

    pub async fn end_other_sessions(&self, keep: &str) -> Result<()> {
        Ok(self.store().delete_other_sessions(keep).await?)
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
