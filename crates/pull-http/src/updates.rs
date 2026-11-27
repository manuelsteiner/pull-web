//! The devices' update host: `/hub/`, `/hub/dev/` and `/shotstopper/`, the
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
        .route("/hub/dev/manifest.json", get(|s| manifest(s, "hub/dev")))
        .route("/shotstopper/manifest.json", get(|s| manifest(s, "shotstopper")))
        .route("/hub/{file}", get(|s, p| image(s, p, "hub")))
        .route("/hub/dev/{file}", get(|s, p| image(s, p, "hub/dev")))
        .route("/shotstopper/{file}", get(|s, p| image(s, p, "shotstopper")))
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found").into_response()
}

async fn manifest(State(pull): State<Pull>, channel: &'static str) -> Response {
    match pull.firmware_manifest(channel).await {
        Ok(m) => (
            [(header::CONTENT_TYPE, HeaderValue::from_static("application/json")), (header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
            m,
        )
            .into_response(),
        Err(_) => not_found(),
    }
}

async fn image(State(pull): State<Pull>, Path(file): Path<String>, channel: &'static str) -> Response {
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
