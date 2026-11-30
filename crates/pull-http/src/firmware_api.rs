//! Firmware from a script: `Authorization: Bearer <API key>` (Settings → API
//! keys) with `firmware:read`, `firmware:upload` or `firmware:serve`. Phone
//! and hub tokens can't use these routes.

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts, Multipart, Query, State},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use pull_service::Pull;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ApiError;

pub fn router() -> Router<Pull> {
    Router::new()
        .route("/firmware", get(list).post(upload).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .route("/firmware/serve", post(serve))
        .route("/firmware/releases", axum::routing::delete(clear_older))
}

pub struct FirmwareKey;

impl FromRequestParts<Pull> for FirmwareKey {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, pull: &Pull) -> Result<Self, ApiError> {
        let token = parts.headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(str::trim).unwrap_or("");
        let key = match pull.store().api_key_by_token(token).await.map_err(pull_service::Error::from)? {
            Some(k) if !token.is_empty() => k,
            _ => return Err(ApiError::unauthorized("An API key with firmware scopes is needed (Settings → API keys).")),
        };
        let path = parts.extensions.get::<axum::extract::OriginalUri>().map(|u| u.0.path().to_owned()).unwrap_or_else(|| parts.uri.path().to_owned());
        let need = if parts.method == axum::http::Method::GET { "firmware:read" } else if path.ends_with("/serve") { "firmware:serve" } else { "firmware:upload" };
        if !key.has(need) {
            return Err(ApiError(StatusCode::FORBIDDEN, format!("This key lacks the scope {need}.")));
        }
        Ok(FirmwareKey)
    }
}

fn err(status: StatusCode, code: &str, msg: String) -> Response {
    (status, Json(json!({ "error": code, "message": msg }))).into_response()
}

fn answer(r: pull_service::Result<pull_service::Release>, channel: Option<&str>, created: bool) -> Response {
    match r {
        Ok(r) => (
            if created { StatusCode::CREATED } else { StatusCode::OK },
            Json(json!({ "product": r.product, "version": r.version, "build": r.build, "file": r.file, "size": r.size, "sha256": r.sha256, "channel": channel })),
        )
            .into_response(),
        Err(pull_service::Error::Invalid(m)) => err(StatusCode::BAD_REQUEST, "validation", m),
        Err(pull_service::Error::Conflict(m)) => err(StatusCode::CONFLICT, "conflict", m),
        Err(pull_service::Error::NotFound) => err(StatusCode::NOT_FOUND, "not_found", "No such channel or build.".into()),
        Err(e) => ApiError::from(e).into_response(),
    }
}

/// Every uploaded release and what each channel serves.
async fn list(State(pull): State<Pull>, _: FirmwareKey) -> Result<Json<Value>, ApiError> {
    let fw = pull.firmware().await?;
    Ok(Json(json!({
        "releases": fw.releases.iter().map(|r| json!({
            "product": r.product, "version": r.version, "build": r.build, "file": r.file, "size": r.size,
            "uploaded_at": r.uploaded_at, "served_by": fw.served_by(&r.id),
        })).collect::<Vec<_>>(),
        "channels": fw.channels.iter().map(|c| {
            let r = c.release_id.as_ref().and_then(|id| fw.releases.iter().find(|r| &r.id == id));
            json!({ "channel": c.channel, "build": r.map(|r| r.build), "version": r.map(|r| r.version.clone()) })
        }).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
struct UploadQuery {
    /// Serve it from this channel too (`hub`, `hub/dev`, …); absent: store only.
    channel: Option<String>,
}

/// multipart: `manifest` (manifest.json) and `image` (the .bin), as
/// tools/ota-release.sh writes them.
async fn upload(State(pull): State<Pull>, _: FirmwareKey, Query(q): Query<UploadQuery>, mut m: Multipart) -> Response {
    let (mut manifest, mut image) = (None, None);
    loop {
        match m.next_field().await {
            Ok(Some(f)) => {
                let name = f.name().unwrap_or("").to_owned();
                let file = f.file_name().unwrap_or("").to_ascii_lowercase();
                let Ok(bytes) = f.bytes().await else { return err(StatusCode::BAD_REQUEST, "validation", "The upload was cut off.".into()) };
                match name.as_str() {
                    "manifest" => manifest = Some(bytes.to_vec()),
                    "image" => image = Some(bytes.to_vec()),
                    // Like the web: two files, told apart by name.
                    _ if file.ends_with(".json") => manifest = Some(bytes.to_vec()),
                    _ => image = Some(bytes.to_vec()),
                }
            }
            Ok(None) => break,
            Err(e) => return err(StatusCode::BAD_REQUEST, "validation", format!("Bad upload: {e}")),
        }
    }
    let (Some(manifest), Some(image)) = (manifest, image) else {
        return err(StatusCode::BAD_REQUEST, "validation", "Send both parts: manifest (manifest.json) and image (the .bin).".into());
    };
    let channel = q.channel.filter(|c| !c.is_empty());
    let r = pull.store_firmware(channel.as_deref(), &manifest, image).await;
    answer(r, channel.as_deref(), true)
}

#[derive(Deserialize)]
struct ServeBody {
    channel: String,
    build: i64,
}

/// Serve an uploaded build from a channel (a dev build released to `hub`).
/// Only a higher build than the channel serves: hubs never install a lower
/// one, so this is never a rollback.
async fn serve(State(pull): State<Pull>, _: FirmwareKey, Json(b): Json<ServeBody>) -> Response {
    let r = pull.serve_build(&b.channel, b.build).await;
    answer(r, Some(&b.channel), false)
}

#[derive(Deserialize)]
struct ClearQuery {
    channel: String,
    keep: Option<String>,
}

/// `DELETE /firmware/releases?channel=hub/dev&keep=served`: delete the stored
/// releases of the channel's product older than what it serves and served
/// nowhere (the Firmware page's "Clear older versions"). `keep=served` is
/// required, so a bare DELETE never clears anything.
async fn clear_older(State(pull): State<Pull>, _: FirmwareKey, Query(q): Query<ClearQuery>) -> Response {
    if q.keep.as_deref() != Some("served") {
        return err(StatusCode::BAD_REQUEST, "validation", "Add keep=served: it deletes all but what is served.".into());
    }
    match pull.clear_older(&q.channel).await {
        Ok((gone, kept)) => Json(json!({
            "channel": q.channel,
            "kept": { "version": kept.version, "build": kept.build },
            "deleted": gone.iter().map(|r| json!({ "version": r.version, "build": r.build, "file": r.file })).collect::<Vec<_>>(),
        }))
        .into_response(),
        Err(pull_service::Error::Conflict(m)) => err(StatusCode::CONFLICT, "conflict", m),
        Err(e) => ApiError::from(e).into_response(),
    }
}
