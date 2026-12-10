//! `/hub/*`: the contract in pull-hub/docs/hub-api.md. Status codes, field
//! names and the event stream format must not change.

use std::{convert::Infallible, time::Duration};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{FromRequestParts, Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
};
use pull_service::{Device, DeviceKind, Event, HubShot, Pull, ShotOutcome};
use serde_json::{Value, json};
use tokio::time::{Instant, sleep_until};

use crate::ApiError;

pub fn router(pull: Pull) -> Router<Pull> {
    let r = Router::new()
        .route("/hub/state", get(state))
        .route("/hub/shots", post(create_shot))
        .route("/hub/shots/{id}", patch(patch_shot))
        .route("/hub/events", get(events))
        .route("/hub/beans/{id}/image", get(bean_image))
        .route("/hub/pick", put(put_pick))
        .route("/hub/machine/pre-extraction", put(put_pre_extraction))
        .route("/hub/logs", post(post_logs))
        .route("/hub/care", post(post_care))
        .route("/hub/runs", post(post_run));
    r.layer(axum::middleware::from_fn_with_state(pull, log_rejections))
}

/// A failed pre-extraction change: `{"error": code, "message"}` with 409
/// (no login), 400 (bad values), 404, or 502 (La Marzocco).
pub(crate) fn pre_error(e: pull_service::PreError) -> Response {
    use pull_service::PreError;
    let status = match &e {
        PreError::NotConfigured => StatusCode::CONFLICT,
        PreError::Invalid(..) => StatusCode::BAD_REQUEST,
        PreError::NotFound => StatusCode::NOT_FOUND,
        PreError::Lm(_) => StatusCode::BAD_GATEWAY,
    };
    (status, Json(json!({ "error": e.code(), "message": e.message() }))).into_response()
}

pub(crate) fn pre_change(body: &[u8]) -> Result<pull_service::PreChange, pull_service::PreError> {
    serde_json::from_slice(body).map_err(|e| pull_service::PreError::Invalid("range", format!("Not a pre-extraction change: {e}")))
}

/// `PUT /hub/machine/pre-extraction`: change the hub's machine's
/// pre-brewing through La Marzocco; answers once it shows there.
async fn put_pre_extraction(State(pull): State<Pull>, HubAuth(hub): HubAuth, body: Bytes) -> Response {
    let change = match pre_change(&body) {
        Ok(c) => c,
        Err(e) => return pre_error(e),
    };
    let machine_id = match pull.store().hub(&hub.id).await {
        Ok(h) => h.machine_id,
        Err(_) => return pre_error(pull_service::PreError::NotFound),
    };
    let machine = match pull.hub_machine(machine_id.as_deref()).await {
        Ok(Some(m)) => m,
        _ => return pre_error(pull_service::PreError::NotConfigured),
    };
    match pull.set_pre_extraction(&machine.id, &change).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => pre_error(e),
    }
}

/// Every 4xx on the hub API, with the hub's name, at WARN: a refused
/// request leaves a trace (for log uploads also the reason and size).
async fn log_rejections(State(pull): State<Pull>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let (method, path) = (req.method().clone(), req.uri().path().to_owned());
    let token = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(|t| t.trim().to_owned());
    let reason = req.headers().get("x-pull-reason").and_then(|v| v.to_str().ok()).map(|r| r.chars().take(40).collect::<String>());
    let size = req.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    let res = next.run(req).await;
    let status = res.status().as_u16();
    if !(400..500).contains(&status) {
        return res;
    }
    // Refusals are small: read the answer for its message. One that isn't
    // ours (an extractor failing before the handler, e.g. a body cut off
    // mid-transfer) is answered as our JSON too.
    let (mut parts, body) = res.into_parts();
    let bytes = axum::body::to_bytes(body, 64 * 1024).await.unwrap_or_default();
    let (message, body) = match serde_json::from_slice::<Value>(&bytes) {
        Ok(v) if v.get("message").is_some() => (v["message"].as_str().unwrap_or_default().to_owned(), bytes),
        _ => {
            let text = String::from_utf8_lossy(&bytes).trim().to_owned();
            let code = match status {
                401 => "unauthorized",
                404 => "not_found",
                413 => "too_large",
                415 => "unsupported_media_type",
                429 => "rate_limited",
                _ => "bad_request",
            };
            parts.headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
            parts.headers.remove(header::CONTENT_LENGTH);
            (text.clone(), Bytes::from(json!({ "error": code, "message": text }).to_string()))
        }
    };
    let hub = match &token {
        Some(t) => pull.device_by_token(t).await.ok().flatten().filter(|d| d.kind() == DeviceKind::Hub).map(|d| d.name).unwrap_or_else(|| "unknown token".into()),
        None => "no token".into(),
    };
    tracing::warn!(%method, %path, status, %hub, reason = reason.as_deref().unwrap_or("-"), size, message = %message, "hub request refused");
    Response::from_parts(parts, axum::body::Body::from(body))
}

/// The hub for `Authorization: Bearer <hub token>`, or a 401.
pub struct HubAuth(pub Device);

impl FromRequestParts<Pull> for HubAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, pull: &Pull) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .ok_or_else(|| ApiError::unauthorized("Missing bearer token."))?;
        match pull.device_by_token(token).await? {
            Some(d) if d.kind() == DeviceKind::Hub => Ok(HubAuth(d)),
            _ => Err(ApiError::unauthorized("Unknown hub token.")),
        }
    }
}

/// A JSON body; anything unreadable is a 400 (the hub's queue then drops it).
async fn json_body(body: Bytes) -> Result<Value, ApiError> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(&body).map_err(|_| ApiError::bad("Body must be JSON."))
}

async fn state(State(pull): State<Pull>, HubAuth(hub): HubAuth, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let fw = headers.get("X-Firmware-Version").and_then(|v| v.to_str().ok());
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let battery = pull_service::HubBattery::parse(header("X-Battery"), header("X-Power"));
    let st = pull.hub_state(&hub, fw, battery).await?;
    Ok(Json(serde_json::to_value(st).map_err(|_| ApiError::bad("state"))?))
}

async fn create_shot(State(pull): State<Pull>, HubAuth(hub): HubAuth, body: Bytes) -> Result<Response, ApiError> {
    let body = json_body(body).await?;
    let shot = HubShot::parse(&hub, &body)?;
    let (status, mut out) = match pull.hub_create_shot(shot).await? {
        ShotOutcome::Created { id, bean_missing } => (StatusCode::CREATED, json!({ "id": id, "created": true, "bean_missing": bean_missing })),
        ShotOutcome::Again { id } => (StatusCode::OK, json!({ "id": id, "created": false })),
    };
    curve_reply(&pull, &body, &mut out).await?;
    Ok((status, Json(out)).into_response())
}

async fn patch_shot(State(pull): State<Pull>, HubAuth(hub): HubAuth, Path(id): Path<String>, body: Bytes) -> Result<Json<Value>, ApiError> {
    // 404 before validation: a shot that isn't this hub's doesn't exist for it.
    match pull.shot(&id).await {
        Ok(s) if s.device_id.as_deref() == Some(hub.id.as_str()) => {}
        _ => return Err(ApiError::not_found("Unknown shot.")),
    }
    let body = json_body(body).await?;
    let missing = pull.hub_patch_shot(&hub, &id, &body).await?;
    let mut out = json!({ "id": id, "bean_missing": missing });
    curve_reply(&pull, &body, &mut out).await?;
    Ok(Json(out))
}

/// A curve in the body (`samples`, `samples_total`) is stored, or ignored
/// with `"samples_ignored": true`, never a 400: the hub's queue would drop
/// the shot with it. No `samples`, no field.
async fn curve_reply(pull: &Pull, body: &Value, out: &mut Value) -> Result<(), ApiError> {
    if let (Some(b), Some(id)) = (body.as_object(), out["id"].as_str().map(str::to_owned))
        && let Some(ignored) = pull.attach_curve(&id, b).await?
    {
        out["samples_ignored"] = json!(ignored);
    }
    Ok(())
}

/// A run this hub saw but didn't start (the app that started it saves the
/// record): its curve, attached to that record when it arrives.
async fn post_run(State(pull): State<Pull>, HubAuth(hub): HubAuth, body: Bytes) -> Result<Response, ApiError> {
    if pull.store().hub_runs_last_hour(&hub.id).await.map_err(pull_service::Error::from)? >= 120 {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "At most 120 runs an hour.".into()));
    }
    let body = json_body(body).await?;
    let b = body.as_object().ok_or_else(|| ApiError::bad("Body must be an object."))?;
    let (out, created) = pull.hub_run(&hub, b).await?;
    Ok((if created { StatusCode::CREATED } else { StatusCode::OK }, Json(out)).into_response())
}

async fn put_pick(State(pull): State<Pull>, HubAuth(hub): HubAuth, body: Bytes) -> Result<Json<Value>, ApiError> {
    let body = json_body(body).await?;
    Ok(Json(pull.hub_put_pick(&hub, &body).await?))
}

async fn bean_image(State(pull): State<Pull>, HubAuth(_): HubAuth, Path(id): Path<String>) -> Result<Response, ApiError> {
    let bean = pull.bean(&id).await.map_err(|_| ApiError::not_found("Unknown bean."))?;
    let cutout = bean.cutout_id.ok_or_else(|| ApiError::not_found("No image."))?;
    let img = pull.image(&cutout).await?;
    let (bytes, _) = pull.image_bytes(&img, Some(pull_media::Variant::Hub)).await?;
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("image/png"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    Ok((h, bytes).into_response())
}

/// Server-sent events: `retry: 3000`, then `event: state` with the version
/// whenever it changes, `: ping` after 15 s of silence; ends after 10 minutes.
async fn events(State(pull): State<Pull>, HubAuth(hub): HubAuth) -> Response {
    let mut rx = pull.subscribe();
    let (tx, body_rx) = tokio::sync::mpsc::channel::<Result<Bytes, Infallible>>(8);
    tokio::spawn(async move {
        pull.hub_stream(&hub.id, true);
        let end = Instant::now() + Duration::from_secs(600);
        let send = |s: String| {
            let tx = tx.clone();
            async move { tx.send(Ok(Bytes::from(s))).await.is_ok() }
        };
        let mut last = String::new();
        let mut alive = send("retry: 3000\n\n".into()).await;
        let mut last_write = Instant::now();
        let mut recheck = Instant::now();
        while alive && Instant::now() < end {
            if let Ok(st) = pull.hub_state_body(&hub.id).await
                && st.version != last
            {
                last = st.version;
                alive = send(format!("event: state\ndata: {}\n\n", json!({ "version": last }))).await;
                last_write = Instant::now();
            }
            recheck = recheck.max(Instant::now()) + Duration::from_secs(30);
            // Wait for an event that can change the state, a ping, the safety recheck, or the end.
            loop {
                let ping_at = last_write + Duration::from_secs(15);
                let wake = ping_at.min(recheck).min(end);
                tokio::select! {
                    ev = rx.recv() => match ev {
                        Ok(Event::BeanChanged(_) | Event::ShotCreated(_) | Event::ShotChanged(_)) => break,
                        Ok(Event::PickChanged(h)) if h == hub.id => break,
                        Ok(Event::HubLogs(h)) if h == hub.id => break,
                        Ok(Event::MachineChanged(_)) => break,
                        Ok(_) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => break,
                        Err(_) => { alive = false; break }
                    },
                    _ = sleep_until(wake) => {
                        if Instant::now() >= ping_at && Instant::now() < recheck && Instant::now() < end {
                            alive = send(": ping\n\n".into()).await;
                            last_write = Instant::now();
                            if !alive { break }
                            continue;
                        }
                        break;
                    }
                    _ = tx.closed() => { alive = false; break }
                }
            }
        }
        pull.hub_stream(&hub.id, false);
    });
    let stream = tokio_stream::wrappers::ReceiverStream::new(body_rx);
    let mut h = HeaderMap::new();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    h.insert("X-Accel-Buffering", HeaderValue::from_static("no"));
    (StatusCode::OK, h, Body::from_stream(stream)).into_response()
}

/// `POST /hub/logs`: the hub's recent log text (text/plain, 64 KB at most),
/// on request (`logs_wanted` in the state) or after a crash restart.
/// A cleaning run the hub finished (flush, backflush, detergent backflush).
/// Idempotent per id, like shots: 201 new, 200 again.
async fn post_care(State(pull): State<Pull>, HubAuth(hub): HubAuth, body: Bytes) -> Result<Response, ApiError> {
    let body = json_body(body).await?;
    Ok(match pull.hub_care(&hub, &body).await? {
        pull_service::CareAdded::New(id) => (StatusCode::CREATED, Json(json!({ "id": id, "created": true }))).into_response(),
        pull_service::CareAdded::Again(id) => (StatusCode::OK, Json(json!({ "id": id, "created": false }))).into_response(),
    })
}

async fn post_logs(State(pull): State<Pull>, HubAuth(hub): HubAuth, headers: HeaderMap, body: Bytes) -> Response {
    let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(str::trim).map(str::to_owned);
    if body.len() > pull_service::MAX_LOG {
        return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": "too_large", "message": "Logs are 64 KB at most." }))).into_response();
    }
    let reason = h("x-pull-reason").unwrap_or_default();
    let build = h("x-pull-build").and_then(|v| v.parse().ok());
    let uptime = h("x-pull-uptime-ms").and_then(|v| v.parse().ok());
    match pull.hub_upload_log(&hub, &reason, build, uptime, &body).await {
        Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id }))).into_response(),
        Err(pull_service::Error::Invalid(m)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": "validation", "message": m }))).into_response(),
        Err(pull_service::Error::Conflict(m)) => (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "rate_limited", "message": m }))).into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}
