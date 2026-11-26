//! Sign-in through an OpenID Connect provider (made for Pocket ID, works
//! with any): authorization code flow with PKCE and a nonce, the ID token
//! checked against the provider's JWKS. The owner links an identity once
//! (signed in, from Settings); after that it signs in.

use std::{collections::HashMap, sync::Mutex};

use base64::Engine;
use jsonwebtoken::{DecodingKey, Validation, jwk::JwkSet};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{Error, Pull, Result, fetch, now};

/// The provider as set in Settings.
#[derive(Debug, Clone)]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    /// The button says "Sign in with <label>".
    pub label: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

struct Flow {
    nonce: String,
    verifier: String,
    next: Option<String>,
    link: bool,
    at: i64,
}

#[derive(Default)]
pub(crate) struct Flows(Mutex<HashMap<String, Flow>>);

const FLOW_TTL: i64 = 600;

/// What a finished sign-in at the provider means here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OidcOutcome {
    /// Sign the owner in, then go to `next`.
    SignIn { next: Option<String> },
    /// The identity is now linked (the owner was signed in already).
    Linked { name: String },
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    nonce: Option<String>,
    email: Option<String>,
    preferred_username: Option<String>,
    name: Option<String>,
}

fn b64u(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

async fn discover(issuer: &str) -> Result<Discovery> {
    let url = format!("{}/.well-known/openid-configuration", issuer.trim_end_matches('/'));
    let res = fetch::trusted().get(&url).send().await.map_err(|e| Error::Invalid(format!("Couldn't reach the provider: {}", fetch::describe(&e))))?;
    if !res.status().is_success() {
        return Err(Error::Invalid(format!("The provider answered HTTP {} at {url}.", res.status().as_u16())));
    }
    let d: Discovery = serde_json::from_slice(&fetch::body(res, 256 * 1024).await?).map_err(|e| Error::Invalid(format!("The provider's configuration is unreadable: {e}")))?;
    if d.issuer.trim_end_matches('/') != issuer.trim_end_matches('/') {
        return Err(Error::Invalid(format!("The provider calls itself {}, not {issuer}.", d.issuer)));
    }
    Ok(d)
}

impl Pull {
    pub async fn oidc_config(&self) -> Result<Option<OidcConfig>> {
        let s = self.store();
        let (Some(issuer), Some(client_id)) = (s.setting("oidc_issuer").await?, s.setting("oidc_client_id").await?) else {
            return Ok(None);
        };
        Ok(Some(OidcConfig {
            issuer,
            client_id,
            client_secret: s.setting("oidc_client_secret").await?.filter(|v| !v.is_empty()),
            label: s.setting("oidc_label").await?.filter(|v| !v.is_empty()).unwrap_or_else(|| "Pocket ID".into()),
        }))
    }

    /// Save the provider after checking that it answers. `secret`: `None`
    /// keeps the stored one, `Some("")` clears it.
    pub async fn set_oidc_config(&self, issuer: &str, client_id: &str, secret: Option<&str>, label: &str) -> Result<()> {
        let issuer = issuer.trim().trim_end_matches('/');
        let client_id = client_id.trim();
        if !(issuer.starts_with("https://") || issuer.starts_with("http://")) {
            return Err(Error::Invalid("The issuer is a URL like https://id.example.org.".into()));
        }
        if client_id.is_empty() {
            return Err(Error::Invalid("The client ID is missing.".into()));
        }
        discover(issuer).await?;
        let s = self.store();
        s.set_setting("oidc_issuer", issuer).await?;
        s.set_setting("oidc_client_id", client_id).await?;
        if let Some(sec) = secret {
            s.set_setting("oidc_client_secret", sec.trim()).await?;
        }
        s.set_setting("oidc_label", label.trim()).await?;
        Ok(())
    }

    /// Forget the provider and every linked identity.
    pub async fn remove_oidc(&self) -> Result<()> {
        let s = self.store();
        for k in ["oidc_issuer", "oidc_client_id", "oidc_client_secret", "oidc_label"] {
            s.delete_setting(k).await?;
        }
        for i in s.oidc_identities().await? {
            s.unlink_oidc_identity(&i.issuer, &i.subject).await?;
        }
        Ok(())
    }

    pub async fn oidc_identities(&self) -> Result<Vec<pull_store::OidcIdentity>> {
        Ok(self.store().oidc_identities().await?)
    }

    pub async fn unlink_oidc(&self, issuer: &str, subject: &str) -> Result<()> {
        Ok(self.store().unlink_oidc_identity(issuer, subject).await?)
    }

    /// The provider URL to send the browser to. `link`: the owner is signed
    /// in and links this identity.
    pub async fn oidc_start(&self, base: &str, next: Option<String>, link: bool) -> Result<String> {
        let cfg = self.oidc_config().await?.ok_or_else(|| Error::Invalid("Single sign-on isn't set up.".into()))?;
        let d = discover(&cfg.issuer).await?;
        let state = pull_domain::new_token();
        let nonce = pull_domain::new_token();
        let verifier = format!("{}{}", pull_domain::new_token(), pull_domain::new_token());
        let challenge = b64u(&Sha256::digest(verifier.as_bytes()));
        if let Ok(mut m) = self.0.oidc.0.lock() {
            let t = now();
            m.retain(|_, f| t - f.at < FLOW_TTL);
            if m.len() >= 100 {
                return Err(Error::Conflict("Too many sign-ins in progress; try again in a few minutes.".into()));
            }
            m.insert(state.clone(), Flow { nonce: nonce.clone(), verifier, next, link, at: t });
        }
        let mut u = url::Url::parse(&d.authorization_endpoint).map_err(|_| Error::Invalid("The provider's authorization URL is invalid.".into()))?;
        u.query_pairs_mut()
            .append_pair("response_type", "code")
            .append_pair("client_id", &cfg.client_id)
            .append_pair("redirect_uri", &format!("{base}/oidc/callback"))
            .append_pair("scope", "openid profile email")
            .append_pair("state", &state)
            .append_pair("nonce", &nonce)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        Ok(u.to_string())
    }

    /// Back from the provider with `code` and `state`.
    pub async fn oidc_finish(&self, base: &str, code: &str, state: &str) -> Result<OidcOutcome> {
        let flow = self.0.oidc.0.lock().ok().and_then(|mut m| m.remove(state)).filter(|f| now() - f.at < FLOW_TTL);
        let Some(flow) = flow else {
            return Err(Error::Invalid("That sign-in took too long or was already used; try again.".into()));
        };
        let cfg = self.oidc_config().await?.ok_or_else(|| Error::Invalid("Single sign-on isn't set up.".into()))?;
        let d = discover(&cfg.issuer).await?;

        let redirect = format!("{base}/oidc/callback");
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect.as_str()),
            ("code_verifier", flow.verifier.as_str()),
            ("client_id", cfg.client_id.as_str()),
        ];
        if let Some(sec) = cfg.client_secret.as_deref() {
            form.push(("client_secret", sec));
        }
        let res = fetch::trusted()
            .post(&d.token_endpoint)
            .form(&form)
            .send()
            .await
            .map_err(|e| Error::Invalid(format!("Couldn't reach the provider: {}", fetch::describe(&e))))?;
        let ok = res.status().is_success();
        let body = fetch::body(res, 256 * 1024).await?;
        if !ok {
            return Err(Error::Invalid(format!("The provider refused the sign-in: {}", String::from_utf8_lossy(&body).chars().take(200).collect::<String>())));
        }
        #[derive(Deserialize)]
        struct TokenResponse {
            id_token: String,
        }
        let t: TokenResponse = serde_json::from_slice(&body).map_err(|_| Error::Invalid("The provider sent no ID token.".into()))?;

        let jwks_res = fetch::trusted().get(&d.jwks_uri).send().await.map_err(|e| Error::Invalid(format!("Couldn't fetch the provider's keys: {}", fetch::describe(&e))))?;
        let jwks: JwkSet = serde_json::from_slice(&fetch::body(jwks_res, 256 * 1024).await?).map_err(|_| Error::Invalid("The provider's keys are unreadable.".into()))?;
        let header = jsonwebtoken::decode_header(&t.id_token).map_err(|_| Error::Invalid("The ID token is malformed.".into()))?;
        let jwk = match &header.kid {
            Some(kid) => jwks.find(kid),
            None if jwks.keys.len() == 1 => jwks.keys.first(),
            None => None,
        }
        .ok_or_else(|| Error::Invalid("The ID token's key isn't among the provider's keys.".into()))?;
        let key = DecodingKey::from_jwk(jwk).map_err(|_| Error::Invalid("The provider's key is unusable.".into()))?;
        let mut v = Validation::new(header.alg);
        v.set_issuer(&[d.issuer.as_str()]);
        v.set_audience(&[cfg.client_id.as_str()]);
        v.leeway = 60;
        let claims = jsonwebtoken::decode::<Claims>(&t.id_token, &key, &v).map_err(|e| Error::Invalid(format!("The ID token didn't check out ({e}).")))?.claims;
        if claims.nonce.as_deref() != Some(flow.nonce.as_str()) {
            return Err(Error::Invalid("The ID token's nonce doesn't match.".into()));
        }

        let issuer = d.issuer.trim_end_matches('/');
        if flow.link {
            let name = claims.email.or(claims.preferred_username).or(claims.name).unwrap_or_else(|| claims.sub.clone());
            self.store().link_oidc_identity(issuer, &claims.sub, &name).await?;
            return Ok(OidcOutcome::Linked { name });
        }
        if self.store().use_oidc_identity(issuer, &claims.sub).await? {
            Ok(OidcOutcome::SignIn { next: flow.next })
        } else {
            Err(Error::Invalid(format!("This {} account isn't linked. Sign in with your password and link it in Settings.", cfg.label)))
        }
    }
}
