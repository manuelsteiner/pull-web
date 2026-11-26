//! Passkey sign-in for the owner (webauthn-rs). The relying party is the
//! host of the base URL, so passkeys work on the public name (HTTPS) and on
//! `localhost`, not on a bare LAN IP.

use std::{collections::HashMap, sync::Mutex};

use webauthn_rs::prelude::{
    CreationChallengeResponse, CredentialID, Passkey, PasskeyAuthentication, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential,
    RequestChallengeResponse, Url, Uuid, Webauthn, WebauthnBuilder,
};

use crate::{Error, Pull, Result, now};

/// A ceremony started and not finished yet (in memory; five minutes).
pub(crate) enum Pending {
    Register(PasskeyRegistration),
    Login(PasskeyAuthentication),
}

#[derive(Default)]
pub(crate) struct Ceremonies(Mutex<HashMap<String, (Pending, i64)>>);

const CEREMONY_TTL: i64 = 300;

impl Ceremonies {
    fn put(&self, key: String, p: Pending) {
        if let Ok(mut m) = self.0.lock() {
            let t = now();
            m.retain(|_, (_, at)| t - *at < CEREMONY_TTL);
            if m.len() < 100 {
                m.insert(key, (p, t));
            }
        }
    }

    fn take(&self, key: &str) -> Option<Pending> {
        let (p, at) = self.0.lock().ok()?.remove(key)?;
        (now() - at < CEREMONY_TTL).then_some(p)
    }
}

/// A passkey as Settings lists it.
#[derive(Debug, Clone)]
pub struct PasskeyInfo {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

fn webauthn(base: &str) -> Result<Webauthn> {
    let unavailable = || Error::Invalid("Passkeys need the server's name over HTTPS (or localhost), not an IP address.".into());
    let origin = Url::parse(base).map_err(|_| unavailable())?;
    let rp_id = origin.domain().ok_or_else(unavailable)?.to_owned();
    if origin.scheme() != "https" && rp_id != "localhost" {
        return Err(unavailable());
    }
    WebauthnBuilder::new(&rp_id, &origin).and_then(|b| b.rp_name("PULL").build()).map_err(|_| unavailable())
}

fn cred_id_string(id: &CredentialID) -> String {
    serde_json::to_value(id).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

fn webauthn_failed(e: impl std::fmt::Display) -> Error {
    tracing::info!("passkey: {e}");
    Error::Unauthorized
}

impl Pull {
    /// Whether passkeys can work at this base URL.
    pub fn passkeys_possible(&self, base: &str) -> bool {
        webauthn(base).is_ok()
    }

    pub async fn passkeys(&self) -> Result<Vec<PasskeyInfo>> {
        Ok(self
            .store()
            .passkeys()
            .await?
            .into_iter()
            .map(|p| PasskeyInfo { id: p.id, name: p.name, created_at: p.created_at, last_used_at: p.last_used_at })
            .collect())
    }

    async fn stored_passkeys(&self) -> Result<Vec<Passkey>> {
        Ok(self.store().passkeys().await?.into_iter().filter_map(|p| serde_json::from_str(&p.credential).ok()).collect())
    }

    /// The owner's stable WebAuthn user handle.
    async fn owner_handle(&self) -> Result<Uuid> {
        if let Some(u) = self.store().setting("owner_handle").await?.and_then(|s| Uuid::parse_str(&s).ok()) {
            return Ok(u);
        }
        let u = Uuid::new_v4();
        self.store().set_setting("owner_handle", &u.to_string()).await?;
        Ok(u)
    }

    /// Start adding a passkey (signed in). `key` ties start and finish (the session).
    pub async fn passkey_register_start(&self, base: &str, key: &str) -> Result<CreationChallengeResponse> {
        let w = webauthn(base)?;
        let user = self.owner_name().await?;
        let exclude: Vec<CredentialID> = self.stored_passkeys().await?.iter().map(|p| p.cred_id().clone()).collect();
        let (ccr, state) = w
            .start_passkey_registration(self.owner_handle().await?, &user, &user, Some(exclude))
            .map_err(|e| Error::Invalid(format!("Couldn't start: {e}")))?;
        self.0.ceremonies.put(format!("reg:{key}"), Pending::Register(state));
        Ok(ccr)
    }

    pub async fn passkey_register_finish(&self, base: &str, key: &str, name: &str, cred: &RegisterPublicKeyCredential) -> Result<()> {
        let w = webauthn(base)?;
        let Some(Pending::Register(state)) = self.0.ceremonies.take(&format!("reg:{key}")) else {
            return Err(Error::Invalid("That took too long; try again.".into()));
        };
        let pk = w.finish_passkey_registration(cred, &state).map_err(|e| Error::Invalid(format!("The passkey wasn't accepted ({e}).")))?;
        let json = serde_json::to_string(&pk).map_err(|e| Error::Internal(e.to_string()))?;
        Ok(self.store().add_passkey(&cred_id_string(pk.cred_id()), name, &json).await?)
    }

    /// Start a passkey sign-in; returns the ceremony id and the options.
    pub async fn passkey_login_start(&self, base: &str) -> Result<(String, RequestChallengeResponse)> {
        let w = webauthn(base)?;
        let keys = self.stored_passkeys().await?;
        if keys.is_empty() {
            return Err(Error::Invalid("No passkey is set up yet. Sign in with your password and add one in Settings.".into()));
        }
        let (rcr, state) = w.start_passkey_authentication(&keys).map_err(|e| Error::Invalid(format!("Couldn't start: {e}")))?;
        let id = pull_domain::new_token();
        self.0.ceremonies.put(format!("login:{id}"), Pending::Login(state));
        Ok((id, rcr))
    }

    /// Finish a passkey sign-in; `Ok` means the owner is back.
    pub async fn passkey_login_finish(&self, base: &str, id: &str, cred: &PublicKeyCredential) -> Result<()> {
        let w = webauthn(base)?;
        let Some(Pending::Login(state)) = self.0.ceremonies.take(&format!("login:{id}")) else {
            return Err(Error::Unauthorized);
        };
        let res = w.finish_passkey_authentication(cred, &state).map_err(webauthn_failed)?;
        let cid = cred_id_string(res.cred_id());
        // Keep the counter and backup state current.
        let mut updated = None;
        for row in self.store().passkeys().await? {
            if row.id == cid
                && let Ok(mut pk) = serde_json::from_str::<Passkey>(&row.credential)
                && pk.update_credential(&res) == Some(true)
            {
                updated = serde_json::to_string(&pk).ok();
            }
        }
        self.store().used_passkey(&cid, updated.as_deref()).await?;
        Ok(())
    }

    pub async fn delete_passkey(&self, id: &str) -> Result<()> {
        Ok(self.store().delete_passkey(id).await?)
    }

    /// A session for a sign-in method other than the password.
    pub async fn start_session_with(&self, method: &str, token_hash: &str, expires_at: i64, user_agent: &str) -> Result<()> {
        Ok(self.store().create_session(token_hash, method, expires_at, user_agent).await?)
    }
}
