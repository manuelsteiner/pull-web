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
    Router::new()
        .route("/hub/manifest.json", get(|s| manifest(s, "hub")))
        .route("/hub/{name}/manifest.json", get(named_manifest))
        .route("/shotstopper/manifest.json", get(|s| manifest(s, "shotstopper")))
        .route("/hub/{name}", get(|s, p| image(s, p, "hub")))
        .route("/hub/{name}/{file}", get(named_image))
        .route("/shotstopper/{file}", get(|s, p| image(s, p, "shotstopper")))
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
