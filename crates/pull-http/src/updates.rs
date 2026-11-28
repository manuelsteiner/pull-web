//! The devices' update host: `/hub/`, `/hub/<channel>/` and `/shotstopper/`, the
//! same layout as a static update host (pull-hub `docs/updates.md`). No
//! auth: the devices fetch without a token, and the signature, not the
//! server, makes an image trusted.

use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use pull_service::Pull;

pub fn router() -> Router<Pull> {
    let r = Router::new()
        .route("/hub/manifest.json", get(|s| manifest(s, "hub")))
        .route("/hub/{name}/manifest.json", get(named_manifest))
        .route("/shotstopper/manifest.json", get(|s| manifest(s, "shotstopper")))
        .route("/hub/{name}", get(|s, p| image(s, p, "hub")))
        .route("/hub/{name}/{file}", get(named_image))
        .route("/shotstopper/{file}", get(|s, p| image(s, p, "shotstopper")));
    r.layer(axum::middleware::from_fn(log_fetch))
}

/// Every manifest and image fetch at INFO: path, client, status, bytes,
/// user agent (behind a port forward the client is the forward's address;
/// X-Forwarded-For is shown when a proxy sets it).
async fn log_fetch(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let path = req.uri().path().to_owned();
    let peer = req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0.ip().to_string()).unwrap_or_else(|| "-".into());
    let fwd = req.headers().get("x-forwarded-for").and_then(|v| v.to_str().ok()).map(str::to_owned);
    let ua = req.headers().get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("-").chars().take(80).collect::<String>();
    let method = req.method().clone();
    let res = next.run(req).await;
    let bytes = res.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).or_else(|| axum::body::HttpBody::size_hint(res.body()).exact()).unwrap_or(0);
    let client = fwd.map(|f| format!("{f} (via {peer})")).unwrap_or(peer);
    tracing::info!(%method, %path, %client, status = res.status().as_u16(), bytes, %ua, "update host");
    res
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found").into_response()
}

/// `/hub/<name>/…`: a named channel (a board set to `<host>/hub/<name>`).
async fn named_manifest(s: State<Pull>, Path(name): Path<String>) -> Response {
    manifest(s, &format!("hub/{name}")).await
}

async fn named_image(s: State<Pull>, Path((name, file)): Path<(String, String)>) -> Response {
    image(s, Path(file), &format!("hub/{name}")).await
}

async fn manifest(State(pull): State<Pull>, channel: &str) -> Response {
    if !pull_domain::firmware::is_channel(channel) {
        return not_found();
    }
    match pull.firmware_manifest(channel).await {
        Ok(m) => (
            [(header::CONTENT_TYPE, HeaderValue::from_static("application/json")), (header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
            m,
        )
            .into_response(),
        Err(_) => not_found(),
    }
}

async fn image(State(pull): State<Pull>, Path(file): Path<String>, channel: &str) -> Response {
    match pull.firmware_image(channel, &file).await {
        // A release's file name is never reused for other bytes.
        Ok(b) => (
            [
                (header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream")),
                (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable")),
            ],
            b,
        )
            .into_response(),
        Err(_) => not_found(),
    }
}
