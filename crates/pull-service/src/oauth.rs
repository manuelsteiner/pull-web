//! pull-web as its own OAuth 2.1 authorization server for `/mcp`
//! (docs/mcp.md): Dynamic Client Registration and Client ID Metadata
//! Documents, the authorization code flow with PKCE (S256 only), access
//! tokens bound to the `/mcp` resource, rotating refresh tokens.

use base64::Engine;
use pull_store::{CODE_TTL, OAuthClient, OAuthCode, TokenPair};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{Device, Error, Pull, Result, fetch, now};

/// The one scope: everything the MCP tools can do.
pub const SCOPE: &str = "pull";

/// A client's registration request (RFC 7591), the fields we use.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct Registration {
    pub client_name: Option<String>,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
    pub token_endpoint_auth_method: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Registered {
    pub client_id: String,
    pub client_secret: Option<String>,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub auth_method: &'static str,
    pub issued_at: i64,
}

/// `/oauth/authorize` query parameters.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct AuthorizeRequest {
    pub response_type: Option<String>,
    pub client_id: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    pub state: Option<String>,
    pub scope: Option<String>,
    pub resource: Option<String>,
}

/// A checked authorization request, ready for the consent page.
#[derive(Debug, Clone)]
pub struct Authorize {
    pub client: OAuthClient,
    pub redirect_uri: String,
    pub challenge: String,
    pub state: Option<String>,
    /// What the client asked for, normalized (the consent page's ticks):
    /// `pull` or nothing means the assistant defaults.
    pub scope: String,
}

impl Authorize {
    /// Where the browser goes back to, for the consent page ("claude.ai").
    pub fn return_host(&self) -> String {
        url::Url::parse(&self.redirect_uri).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
    }
}

/// Why an authorization request can't go on.
#[derive(Debug, Clone)]
pub enum AuthorizeError {
    /// The client or redirect URI can't be trusted: show the message, don't redirect.
    Page(String),
    /// Send the browser back to the client with this URL (carries `error`).
    Redirect(String),
}

/// `/oauth/token` form fields.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct TokenRequest {
    pub grant_type: Option<String>,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub code_verifier: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub refresh_token: Option<String>,
    pub resource: Option<String>,
}

/// An OAuth error response (RFC 6749 §5.2).
#[derive(Debug, Clone)]
pub struct OAuthError {
    pub status: u16,
    pub error: &'static str,
    pub description: String,
}

impl OAuthError {
    fn new(error: &'static str, description: impl Into<String>) -> OAuthError {
        let status = if error == "invalid_client" { 401 } else { 400 };
        OAuthError { status, error, description: description.into() }
    }
}

impl From<Error> for OAuthError {
    fn from(e: Error) -> Self {
        match e {
            Error::Invalid(m) => OAuthError::new("invalid_request", m),
            Error::NotFound => OAuthError::new("invalid_grant", "unknown or expired"),
            other => OAuthError { status: 500, error: "server_error", description: other.to_string() },
        }
    }
}

/// A redirect URI we accept: https anywhere, or http on loopback (native apps,
/// RFC 8252). No fragments.
pub fn redirect_uri_ok(uri: &str) -> bool {
    let Ok(u) = url::Url::parse(uri) else { return false };
    if u.fragment().is_some() || !u.username().is_empty() || u.password().is_some() {
        return false;
    }
    match u.scheme() {
        "https" => u.host_str().is_some(),
        "http" => is_loopback(&u),
        _ => false,
    }
}

fn is_loopback(u: &url::Url) -> bool {
    matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// Whether `given` matches a registered URI: exactly, or for loopback with
/// any port (RFC 8252 §7.3).
fn redirect_matches(registered: &[String], given: &str) -> bool {
    registered.iter().any(|r| {
        if r == given {
            return true;
        }
        match (url::Url::parse(r), url::Url::parse(given)) {
            (Ok(mut a), Ok(mut b)) if a.scheme() == "http" && is_loopback(&a) => {
                let _ = a.set_port(None);
                let _ = b.set_port(None);
                a == b
            }
            _ => false,
        }
    })
}

/// `BASE64URL(SHA256(verifier)) == challenge`.
pub fn pkce_ok(verifier: &str, challenge: &str) -> bool {
    let valid = (43..=128).contains(&verifier.len()) && verifier.bytes().all(|c| c.is_ascii_alphanumeric() || b"-._~".contains(&c));
    valid && base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())) == challenge
}

/// `uri` with query parameters added.
fn with_query(uri: &str, params: &[(&str, &str)]) -> String {
    match url::Url::parse(uri) {
        Ok(mut u) => {
            {
                let mut q = u.query_pairs_mut();
                for (k, v) in params {
                    q.append_pair(k, v);
                }
            }
            u.to_string()
        }
        Err(_) => uri.to_owned(),
    }
}

/// Resources are compared without a trailing slash.
fn same_resource(a: &str, b: &str) -> bool {
    a.trim_end_matches('/') == b.trim_end_matches('/')
}

const MAX_PENDING_CLIENTS: i64 = 50;

#[derive(Deserialize)]
struct MetadataDocument {
    client_id: String,
    client_name: Option<String>,
    #[serde(default)]
    redirect_uris: Vec<String>,
    token_endpoint_auth_method: Option<String>,
}

impl Pull {
    /// Dynamic Client Registration (RFC 7591).
    pub async fn oauth_register(&self, r: Registration) -> Result<Registered> {
        if r.redirect_uris.is_empty() || r.redirect_uris.len() > 10 {
            return Err(Error::Invalid("redirect_uris must list 1 to 10 URIs".into()));
        }
        if let Some(bad) = r.redirect_uris.iter().find(|u| !redirect_uri_ok(u)) {
            return Err(Error::Invalid(format!("redirect URI not allowed: {bad}")));
        }
        if self.0.store.pending_oauth_clients().await? >= MAX_PENDING_CLIENTS {
            return Err(Error::Conflict("too many pending registrations; try again tomorrow".into()));
        }
        let auth_method = match r.token_endpoint_auth_method.as_deref() {
            None | Some("none") => "none",
            Some("client_secret_post") => "client_secret_post",
            Some("client_secret_basic") => "client_secret_basic",
            Some(other) => return Err(Error::Invalid(format!("token_endpoint_auth_method {other} is not supported"))),
        };
        let name = r.client_name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("Assistant");
        let name: String = name.chars().take(100).collect();
        let id = pull_domain::new_token();
        let secret = (auth_method != "none").then(pull_domain::new_token);
        let c = self.0.store.upsert_oauth_client(&id, &name, &r.redirect_uris, secret.as_deref(), false).await?;
        Ok(Registered {
            client_id: c.id,
            client_secret: secret,
            client_name: c.name,
            redirect_uris: r.redirect_uris,
            auth_method,
            issued_at: c.created_at,
        })
    }

    /// A client by id; a URL id is a Client ID Metadata Document, fetched
    /// (again) and stored.
    async fn oauth_client_for(&self, client_id: &str) -> Result<OAuthClient> {
        if !client_id.starts_with("https://") {
            return Ok(self.0.store.oauth_client(client_id).await?);
        }
        let (body, _) = fetch::get(client_id, 64 * 1024).await?;
        let doc: MetadataDocument = serde_json::from_slice(&body).map_err(|e| Error::Invalid(format!("client metadata: {e}")))?;
        if doc.client_id != client_id {
            return Err(Error::Invalid("client metadata: client_id doesn't match its URL".into()));
        }
        if !matches!(doc.token_endpoint_auth_method.as_deref(), None | Some("none")) {
            return Err(Error::Invalid("client metadata: only public clients are supported".into()));
        }
        if doc.redirect_uris.is_empty() || !doc.redirect_uris.iter().all(|u| redirect_uri_ok(u)) {
            return Err(Error::Invalid("client metadata: redirect_uris missing or not allowed".into()));
        }
        let fallback = url::Url::parse(client_id).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_else(|| "Assistant".into());
        let name: String = doc.client_name.unwrap_or(fallback).chars().take(100).collect();
        Ok(self.0.store.upsert_oauth_client(client_id, &name, &doc.redirect_uris, None, true).await?)
    }

    /// Check an authorization request before showing the consent page.
    /// `resource` is this server's `/mcp` URL.
    pub async fn oauth_check(&self, r: &AuthorizeRequest, resource: &str, issuer: &str) -> Result<Authorize, AuthorizeError> {
        let client_id = r.client_id.as_deref().ok_or_else(|| AuthorizeError::Page("The request has no client_id.".into()))?;
        let client = match self.oauth_client_for(client_id).await {
            Ok(c) => c,
            Err(Error::NotFound) => return Err(AuthorizeError::Page("This app isn't registered here. Remove the connector and add it again.".into())),
            Err(e) => return Err(AuthorizeError::Page(e.to_string())),
        };
        let registered = client.redirect_uris();
        let redirect_uri = match r.redirect_uri.as_deref() {
            Some(u) if redirect_matches(&registered, u) => u.to_owned(),
            Some(_) => return Err(AuthorizeError::Page("The return address doesn't match the app's registration.".into())),
            None if registered.len() == 1 => registered[0].clone(),
            None => return Err(AuthorizeError::Page("The request has no redirect_uri.".into())),
        };
        let fail = |error: &str, desc: &str| {
            let mut p = vec![("error", error), ("error_description", desc), ("iss", issuer)];
            if let Some(s) = r.state.as_deref() {
                p.push(("state", s));
            }
            AuthorizeError::Redirect(with_query(&redirect_uri, &p))
        };
        if r.response_type.as_deref() != Some("code") {
            return Err(fail("unsupported_response_type", "only response_type=code"));
        }
        let challenge = match (r.code_challenge.as_deref(), r.code_challenge_method.as_deref()) {
            (Some(c), Some("S256")) if c.len() == 43 => c.to_owned(),
            (Some(_), Some("S256")) => return Err(fail("invalid_request", "malformed code_challenge")),
            _ => return Err(fail("invalid_request", "PKCE with S256 is required")),
        };
        if let Some(res) = r.resource.as_deref()
            && !same_resource(res, resource)
        {
            return Err(fail("invalid_target", "unknown resource"));
        }
        if let Some(scope) = r.scope.as_deref()
            && !scope.split_whitespace().all(|s| s == SCOPE || pull_domain::scopes::is_scope(s))
        {
            return Err(fail("invalid_scope", "scopes are \"pull\" or PULL's own (beans:read, shots:write, …)"));
        }
        let scope = match r.scope.as_deref().map(pull_domain::scopes::normalize).filter(|s| !s.is_empty()) {
            Some(s) => s,
            None => pull_domain::scopes::assistant_defaults().join(" "),
        };
        Ok(Authorize { client, redirect_uri, challenge, state: r.state.clone(), scope })
    }

    /// The owner allowed it: returns the URL to send the browser back to.
    /// `scope`: what the owner ticked (normalized; empty is refused).
    pub async fn oauth_approve(&self, a: &Authorize, resource: &str, issuer: &str, scope: &str) -> Result<String> {
        let scope = pull_domain::scopes::normalize(scope);
        if scope.is_empty() {
            return Err(Error::Invalid("Tick at least one thing it may do.".into()));
        }
        let device = self.0.store.oauth_client_device(&a.client).await?;
        let code = self
            .0
            .store
            .create_oauth_code(&OAuthCode {
                client_id: a.client.id.clone(),
                device_id: device.id,
                redirect_uri: a.redirect_uri.clone(),
                challenge: a.challenge.clone(),
                resource: resource.trim_end_matches('/').to_owned(),
                scope,
                expires_at: now() + CODE_TTL,
            })
            .await?;
        let mut p = vec![("code", code.as_str()), ("iss", issuer)];
        if let Some(s) = a.state.as_deref() {
            p.push(("state", s));
        }
        Ok(with_query(&a.redirect_uri, &p))
    }

    /// The owner said no.
    pub fn oauth_deny(&self, a: &Authorize, issuer: &str) -> String {
        let mut p = vec![("error", "access_denied"), ("iss", issuer)];
        if let Some(s) = a.state.as_deref() {
            p.push(("state", s));
        }
        with_query(&a.redirect_uri, &p)
    }

    /// The token endpoint. `basic` is HTTP Basic client authentication.
    pub async fn oauth_token(&self, r: TokenRequest, basic: Option<(String, String)>) -> Result<TokenPair, OAuthError> {
        let (client_id, secret) = match basic {
            Some((id, s)) => (Some(id), Some(s)),
            None => (r.client_id.clone(), r.client_secret.clone()),
        };
        let client_id = client_id.ok_or_else(|| OAuthError::new("invalid_client", "client_id is missing"))?;
        let client = self.0.store.oauth_client(&client_id).await.map_err(|_| OAuthError::new("invalid_client", "unknown client"))?;
        if let Some(hash) = &client.secret_hash
            && secret.as_deref().map(pull_domain::token_hash).as_deref() != Some(hash.as_str())
        {
            return Err(OAuthError::new("invalid_client", "wrong client secret"));
        }
        match r.grant_type.as_deref() {
            Some("authorization_code") => {
                let code = r.code.as_deref().ok_or_else(|| OAuthError::new("invalid_request", "code is missing"))?;
                let c = self.0.store.take_oauth_code(code).await.map_err(|_| OAuthError::new("invalid_grant", "unknown, used or expired code"))?;
                if c.client_id != client.id {
                    return Err(OAuthError::new("invalid_grant", "code was issued to another client"));
                }
                if r.redirect_uri.as_deref().is_some_and(|u| u != c.redirect_uri) {
                    return Err(OAuthError::new("invalid_grant", "redirect_uri doesn't match"));
                }
                if !r.code_verifier.as_deref().is_some_and(|v| pkce_ok(v, &c.challenge)) {
                    return Err(OAuthError::new("invalid_grant", "PKCE verification failed"));
                }
                if r.resource.as_deref().is_some_and(|res| !same_resource(res, &c.resource)) {
                    return Err(OAuthError::new("invalid_target", "resource doesn't match the authorization"));
                }
                Ok(self.0.store.issue_oauth_tokens(&client.id, &c.device_id, &c.resource, &c.scope).await.map_err(Error::from)?)
            }
            Some("refresh_token") => {
                let tok = r.refresh_token.as_deref().ok_or_else(|| OAuthError::new("invalid_request", "refresh_token is missing"))?;
                let g = self.0.store.take_refresh_token(tok).await.map_err(|_| OAuthError::new("invalid_grant", "unknown, used or expired refresh token"))?;
                if g.client_id != client.id {
                    return Err(OAuthError::new("invalid_grant", "token was issued to another client"));
                }
                let device = self.0.store.device(&g.device_id).await.map_err(|_| OAuthError::new("invalid_grant", "revoked"))?;
                if device.revoked_at.is_some() {
                    return Err(OAuthError::new("invalid_grant", "access was revoked"));
                }
                if r.resource.as_deref().is_some_and(|res| !same_resource(res, &g.resource)) {
                    return Err(OAuthError::new("invalid_target", "resource doesn't match the authorization"));
                }
                Ok(self.0.store.issue_oauth_tokens(&client.id, &g.device_id, &g.resource, &g.scope).await.map_err(Error::from)?)
            }
            Some(_) => Err(OAuthError::new("unsupported_grant_type", "authorization_code or refresh_token")),
            None => Err(OAuthError::new("invalid_request", "grant_type is missing")),
        }
    }

    /// Who is calling `/mcp`: an OAuth access token for `resource`, or an
    /// assistant's static token from Settings.
    /// Who calls `/mcp`, and the scopes they have: a connector's OAuth
    /// token (its sign-in's scopes) or an API key.
    pub async fn mcp_caller(&self, bearer: &str, resource: &str) -> Result<Option<(Device, String)>> {
        if let Some(d) = self.0.store.device_by_access_token(bearer, resource.trim_end_matches('/')).await? {
            let _ = self.0.store.touch_device(&d.id, None).await;
            let scope = self.0.store.access_token_scope(bearer).await?.unwrap_or_default();
            return Ok(Some((d, pull_domain::scopes::normalize(&scope))));
        }
        Ok(self.0.store.api_key_by_token(bearer).await?.map(|k| {
            let d = Device { id: k.id, kind: "agent".into(), name: k.name, version: None, platform: None, created_at: k.created_at, last_seen_at: k.last_used_at, revoked_at: None };
            (d, k.scopes)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256() {
        // RFC 7636 appendix B.
        assert!(pkce_ok("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert!(!pkce_ok("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXX", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert!(!pkce_ok("short", "x"));
    }

    #[test]
    fn redirect_uris() {
        assert!(redirect_uri_ok("https://claude.ai/api/mcp/auth_callback"));
        assert!(redirect_uri_ok("http://localhost:33418/callback"));
        assert!(redirect_uri_ok("http://127.0.0.1/cb"));
        assert!(!redirect_uri_ok("http://example.com/cb"));
        assert!(!redirect_uri_ok("https://claude.ai/cb#frag"));
        assert!(!redirect_uri_ok("javascript:alert(1)"));
        let reg = vec!["http://localhost:1000/cb".to_owned(), "https://claude.ai/api/mcp/auth_callback".to_owned()];
        assert!(redirect_matches(&reg, "http://localhost:5555/cb"));
        assert!(!redirect_matches(&reg, "http://localhost:5555/other"));
        assert!(redirect_matches(&reg, "https://claude.ai/api/mcp/auth_callback"));
        assert!(!redirect_matches(&reg, "https://claude.ai/api/mcp/auth_callback2"));
    }
}
