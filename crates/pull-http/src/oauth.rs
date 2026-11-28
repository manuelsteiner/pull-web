//! OAuth for `/mcp` (docs/mcp.md): metadata, registration, tokens, and the
//! bearer check in front of the MCP service. The authorize page (sign-in
//! and consent) is a web page in `pull-ui`.

use axum::{
    Form, Json, Router,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::Engine;
use pull_service::{OAuthError, Pull, Registration, SCOPE, TokenRequest};
use serde_json::json;

pub fn router(pull: Pull) -> Router<Pull> {
    let mcp = Router::new()
        .nest_service("/mcp", pull_mcp::service(pull.clone()))
        .layer(middleware::from_fn_with_state(pull, mcp_auth));
    Router::new()
        .route("/.well-known/oauth-protected-resource", get(protected_resource))
        .route("/.well-known/oauth-protected-resource/mcp", get(protected_resource))
        .route("/.well-known/oauth-authorization-server", get(authorization_server))
        .route("/.well-known/openid-configuration", get(authorization_server))
        .route("/oauth/register", post(register))
        .route("/oauth/token", post(token))
        .merge(mcp)
}

fn host(h: &HeaderMap) -> Option<&str> {
    h.get(header::HOST).and_then(|v| v.to_str().ok())
}

/// Metadata may be read by browser-based clients.
fn public_json(v: serde_json::Value) -> Response {
    let mut r = Json(v).into_response();
    r.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    r
}

async fn protected_resource(State(pull): State<Pull>, h: HeaderMap) -> Response {
    let base = pull.base_url(host(&h));
    public_json(json!({
        "resource": format!("{base}/mcp"),
        "authorization_servers": [base],
        "scopes_supported": [SCOPE],
        "bearer_methods_supported": ["header"],
        "resource_name": "PULL",
    }))
}

async fn authorization_server(State(pull): State<Pull>, h: HeaderMap) -> Response {
    let base = pull.base_url(host(&h));
    public_json(json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/oauth/authorize"),
        "token_endpoint": format!("{base}/oauth/token"),
        "registration_endpoint": format!("{base}/oauth/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none", "client_secret_post", "client_secret_basic"],
        "scopes_supported": [SCOPE],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
    }))
}

fn oauth_error(e: OAuthError) -> Response {
    let mut r = (StatusCode::from_u16(e.status).unwrap_or(StatusCode::BAD_REQUEST), Json(json!({"error": e.error, "error_description": e.description}))).into_response();
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn register(State(pull): State<Pull>, Json(r): Json<Registration>) -> Response {
    match pull.oauth_register(r).await {
        Ok(c) => {
            let mut v = json!({
                "client_id": c.client_id,
                "client_id_issued_at": c.issued_at,
                "client_name": c.client_name,
                "redirect_uris": c.redirect_uris,
                "grant_types": ["authorization_code", "refresh_token"],
                "response_types": ["code"],
                "token_endpoint_auth_method": c.auth_method,
                "scope": SCOPE,
            });
            if let Some(s) = c.client_secret {
                v["client_secret"] = json!(s);
                v["client_secret_expires_at"] = json!(0);
            }
            let mut r = (StatusCode::CREATED, Json(v)).into_response();
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        Err(pull_service::Error::Invalid(m)) => {
            (StatusCode::BAD_REQUEST, Json(json!({"error": "invalid_client_metadata", "error_description": m}))).into_response()
        }
        Err(pull_service::Error::Conflict(m)) => (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "temporarily_unavailable", "error_description": m}))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": "server_error", "error_description": e.to_string()}))).into_response(),
    }
}

/// HTTP Basic client authentication: `client_id:client_secret`.
fn basic(h: &HeaderMap) -> Option<(String, String)> {
    let v = h.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Basic ")?;
    let raw = base64::engine::general_purpose::STANDARD.decode(v.trim()).ok()?;
    let s = String::from_utf8(raw).ok()?;
    let (id, secret) = s.split_once(':')?;
    Some((id.to_owned(), secret.to_owned()))
}

async fn token(State(pull): State<Pull>, h: HeaderMap, Form(r): Form<TokenRequest>) -> Response {
    match pull.oauth_token(r, basic(&h)).await {
        Ok(t) => {
            let mut r = Json(json!({
                "access_token": t.access,
                "token_type": "Bearer",
                "expires_in": t.access_expires_in,
                "refresh_token": t.refresh,
                "scope": t.scope,
            }))
            .into_response();
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        Err(e) => oauth_error(e),
    }
}

/// Only callers with a valid token reach the MCP service; it gets the
/// caller's `Device` in the request extensions.
async fn mcp_auth(State(pull): State<Pull>, req: Request, next: Next) -> Response {
    let base = pull.base_url(host(req.headers()));
    let resource = format!("{base}/mcp");
    let bearer = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(|t| t.trim().to_owned());
    let caller = match &bearer {
        Some(t) => pull.mcp_caller(t, &resource).await.ok().flatten(),
        None => None,
    };
    match caller {
        Some((d, scopes)) => {
            // A tool call needs the tool's scope; anything else (listing
            // tools, the handshake) passes.
            let (parts, body) = req.into_parts();
            let Ok(bytes) = axum::body::to_bytes(body, 4 * 1024 * 1024).await else {
                return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({"error": "too_large"}))).into_response();
            };
            if let Ok(msg) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && msg["method"] == "tools/call"
            {
                let tool = msg["params"]["name"].as_str().unwrap_or("");
                let allowed = pull_mcp::tool_scope(tool).is_some_and(|s| pull_domain::scopes::has(&scopes, s));
                if !allowed {
                    let why = match pull_mcp::tool_scope(tool) {
                        Some(s) => format!("Not allowed: this connection lacks the scope {s}. Change it in PULL's Settings → API keys."),
                        None => "Not allowed.".to_owned(),
                    };
                    let answer = json!({"jsonrpc": "2.0", "id": msg["id"], "result": {"content": [{"type": "text", "text": why}], "isError": true}});
                    return Json(answer).into_response();
                }
            }
            let mut req = Request::from_parts(parts, axum::body::Body::from(bytes));
            req.extensions_mut().insert(d);
            next.run(req).await
        }
        None => {
            let mut challenge = format!("Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource/mcp\", scope=\"{SCOPE}\"");
            if bearer.is_some() {
                challenge.push_str(", error=\"invalid_token\"");
            }
            let mut r = (StatusCode::UNAUTHORIZED, Json(json!({"error": "unauthorized"}))).into_response();
            if let Ok(v) = HeaderValue::from_str(&challenge) {
                r.headers_mut().insert(header::WWW_AUTHENTICATE, v);
            }
            r
        }
    }
}
