//! The machine-facing front doors: `/hub/*` (the frozen hub contract,
//! pull-hub/docs/hub-api.md), `/api/v1/*` (phone and assistants), `/files/*`,
//! and the devices' update host (`/hub/manifest.json`, `/shotstopper/…`).
#![forbid(unsafe_code)]

mod api;
mod brews_api;
mod error;
mod firmware_api;
mod hub;
mod manage;
mod oauth;
mod updates;

use axum::{
    Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
    routing::get,
};
use pull_service::Pull;
use serde::Deserialize;

pub use error::ApiError;

/// All machine routes. The web pages are added by the server as the fallback.
pub fn router(pull: Pull) -> Router {
    Router::new()
        .merge(hub::router(pull.clone()))
        .merge(updates::router())
        .merge(oauth::router(pull.clone()))
        .nest("/api/v1", api::router().merge(brews_api::router()).merge(manage::router()).merge(firmware_api::router()))
        .route("/files/{id}", get(file))
        .route("/healthz", get(|| async { "ok" }))
        .with_state(pull)
}

#[derive(Deserialize)]
struct FileQuery {
    variant: Option<String>,
}

/// An image or one of its variants. Ids are random and the URL changes with
/// the file (`?v=`), so responses are cached for good.
async fn file(State(pull): State<Pull>, Path(id): Path<String>, Query(q): Query<FileQuery>) -> Result<Response, ApiError> {
    let img = pull.image(&id).await?;
    let variant = match q.variant.as_deref() {
        None | Some("original") => None,
        Some(v) => Some(pull_media::Variant::parse(v).ok_or_else(|| ApiError::bad("unknown variant"))?),
    };
    let (bytes, mime) = pull.image_bytes(&img, variant).await?;
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(&mime).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    Ok((h, bytes).into_response())
}
