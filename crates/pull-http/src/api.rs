//! `/api/v1`: the phone and assistants (docs/api.md). Bearer device tokens of
//! kind `phone` or `agent`. This is a first slice: beans, shots, hubs, pick,
//! the phone's upload and the match lookup.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{FromRequestParts, Path, Query, State},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, put},
};
use pull_service::{Device, DeviceKind, Pull, now};
use pull_store::{Bean, Brew, BrewEdit, ShotQuery};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::ApiError;

pub fn router() -> Router<Pull> {
    Router::new()
        .route("/me", get(me))
        .route("/beans", get(beans))
        .route("/beans/{id}", get(bean))
        .route("/shots", get(shots).post(create_shot))
        .route("/shots/match", get(match_shots))
        .route("/shots/{id}", get(shot).patch(edit_shot))
        .route("/hubs", get(hubs))
        .route("/hubs/{id}/pick", put(pick))
}

pub struct ClientAuth(pub Device);

impl FromRequestParts<Pull> for ClientAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, pull: &Pull) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .ok_or_else(|| ApiError::unauthorized("unauthorized"))?;
        match pull.device_by_token(token).await? {
            Some(d) if matches!(d.kind(), DeviceKind::Phone | DeviceKind::Agent) => Ok(ClientAuth(d)),
            _ => Err(ApiError::unauthorized("unauthorized")),
        }
    }
}

pub fn bean_json(b: &Bean) -> Value {
    let r = &b.row;
    let img = |id: &Option<String>, sha: &Option<String>| match (id, sha) {
        (Some(id), Some(sha)) => json!({ "id": id, "url": format!("/files/{id}?v={}", &sha[..12]) }),
        _ => Value::Null,
    };
    json!({
        "id": r.id, "name": r.name, "origin": r.origin,
        "roaster": b.roaster_name.as_ref().map(|n| json!({ "id": r.roaster_id, "name": n })),
        "target_g": r.target_g, "dose_dg": r.dose_dg, "roast_date": r.roast_date, "bag_g": r.bag_g,
        "url": r.url, "note": r.note, "archived_at": r.archived_at,
        "created_at": r.created_at, "updated_at": r.updated_at,
        "last_pulled_at": b.last_pulled_at, "shots": b.shots,
        "shots_left": pull_domain::rules::shots_left(r.bag_g, r.dose_dg, b.used_dg),
        "last_grind": b.last_grind,
        "cover": img(&b.cover_id, &b.cover_sha), "cutout": img(&b.cutout_id, &b.cutout_sha),
    })
}

pub fn shot_json(s: &Brew) -> Value {
    json!({
        "id": s.id, "method": s.method,
        "bean": s.bean_id.as_ref().map(|id| json!({ "id": id, "name": s.bean_name, "roaster": s.roaster_name })),
        "started_at": s.started_at, "duration_ds": s.duration_ds, "yield_dg": s.yield_dg, "target_g": s.target_g,
        "source": s.source, "ended": s.ended, "dose_dg": s.dose_dg, "grind": s.grind, "rating": s.rating, "note": s.note,
        "ratio": match (s.yield_dg, s.dose_dg) { (Some(y), Some(d)) if d > 0 => json!((y as f64 / d as f64 * 100.0).round() / 100.0), _ => Value::Null },
        "device": s.device_id.as_ref().map(|id| json!({ "id": id, "name": s.device_name, "kind": s.device_kind })),
        "created_at": s.created_at, "updated_at": s.updated_at,
    })
}

async fn me(ClientAuth(d): ClientAuth) -> Json<Value> {
    Json(json!({ "device_id": d.id, "kind": d.kind, "name": d.name, "server_time": now() }))
}

#[derive(Deserialize)]
struct BeansQuery {
    archived: Option<bool>,
}

async fn beans(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<BeansQuery>) -> Result<Json<Value>, ApiError> {
    let beans = pull.beans(Some(q.archived.unwrap_or(false))).await?;
    Ok(Json(json!({ "beans": beans.iter().map(bean_json).collect::<Vec<_>>() })))
}

async fn bean(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(bean_json(&pull.bean(&id).await?)))
}

#[derive(Deserialize)]
struct ShotsQuery {
    bean_id: Option<String>,
    before: Option<String>,
    limit: Option<i64>,
}

async fn shots(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<ShotsQuery>) -> Result<Json<Value>, ApiError> {
    let before = match q.before.as_deref() {
        Some(c) => {
            let (w, id) = c.split_once(':').ok_or_else(|| ApiError::bad("before must be a cursor from a previous page"))?;
            Some((w.parse().map_err(|_| ApiError::bad("bad cursor"))?, id.to_owned()))
        }
        None => None,
    };
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let list = pull.shots(&ShotQuery { bean_id: q.bean_id, before, limit }).await?;
    let next = (list.len() as i64 == limit).then(|| list.last().map(|s| format!("{}:{}", s.when(), s.id))).flatten();
    Ok(Json(json!({ "shots": list.iter().map(shot_json).collect::<Vec<_>>(), "next": next })))
}

async fn shot(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(shot_json(&pull.shot(&id).await?)))
}

#[derive(Deserialize)]
struct MatchQuery {
    duration_ds: i64,
    started_at: Option<i64>,
    ended_after: Option<i64>,
    window_s: Option<i64>,
}

async fn match_shots(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<MatchQuery>) -> Result<Json<Value>, ApiError> {
    let window = q.window_s.unwrap_or(if q.started_at.is_some() { pull_domain::rules::MATCH_WINDOW_S } else { 120 });
    let list = pull.match_shots(q.duration_ds, q.started_at, q.ended_after, window).await?;
    Ok(Json(json!({ "shots": list.iter().map(shot_json).collect::<Vec<_>>() })))
}

/// `null` clears, a missing key leaves it.
fn patch_field<T: serde::de::DeserializeOwned>(b: &serde_json::Map<String, Value>, k: &str) -> Result<Option<Option<T>>, ApiError> {
    match b.get(k) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => serde_json::from_value(v.clone()).map(|v| Some(Some(v))).map_err(|_| ApiError::bad(format!("{k} has the wrong type"))),
    }
}

async fn edit_shot(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, body: Bytes) -> Result<Json<Value>, ApiError> {
    let v: Value = serde_json::from_slice(&body).map_err(|_| ApiError::bad("Body must be JSON."))?;
    let b = v.as_object().ok_or_else(|| ApiError::bad("Body must be an object."))?;
    let edit = BrewEdit {
        bean_id: patch_field(b, "bean_id")?,
        dose_dg: patch_field(b, "dose_dg")?,
        grind: patch_field::<String>(b, "grind")?.map(Option::unwrap_or_default),
        rating: patch_field(b, "rating")?,
        note: patch_field::<String>(b, "note")?.map(Option::unwrap_or_default),
        yield_dg: None,
    };
    Ok(Json(shot_json(&pull.edit_shot(&id, &edit, Some(&d.id)).await?)))
}

/// The phone saves the shots it started (whoever starts a shot saves it).
async fn create_shot(State(pull): State<Pull>, ClientAuth(d): ClientAuth, body: Bytes) -> Result<Response, ApiError> {
    if d.kind() != DeviceKind::Phone {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only a phone saves shots.".into()));
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| ApiError::bad("Body must be JSON."))?;
    let b = v.as_object().ok_or_else(|| ApiError::bad("Body must be an object."))?;
    if b.get("source").and_then(Value::as_str) != Some("phone") {
        return Err(ApiError::bad("source must be 'phone'."));
    }
    let ended = b.get("ended").and_then(Value::as_str).and_then(pull_domain::Ended::parse).ok_or_else(|| ApiError::bad("ended must be 'auto' or 'manual'."))?;
    let id = b.get("id").and_then(Value::as_str).filter(|s| pull_domain::is_id(s)).ok_or_else(|| ApiError::bad("id must be 15 characters [a-z0-9]."))?;
    let int = |k: &str| b.get(k).and_then(Value::as_i64);
    let rating = int("rating");
    if let Some(r) = rating {
        pull_domain::Rating::new(r).map_err(|e| ApiError::bad(e.0))?;
    }
    let new = pull_store::NewBrew {
        id: id.to_owned(),
        device_id: Some(d.id.clone()),
        started_at: int("started_at"),
        duration_ds: int("duration_ds").filter(|v| *v >= 0).ok_or_else(|| ApiError::bad("duration_ds is required."))?,
        yield_dg: int("yield_dg"),
        target_g: int("target_g"),
        bean_id: b.get("bean_id").and_then(Value::as_str).map(str::to_owned),
        source: Some(pull_domain::Source::Phone),
        ended,
        rating,
        grind: b.get("grind").and_then(Value::as_str).map(str::to_owned),
        dose_dg: int("dose_dg"),
        note: b.get("note").and_then(Value::as_str).map(str::to_owned),
    };
    Ok(match pull.store().create_brew(&new).await.map_err(pull_service::Error::from)? {
        pull_store::Created::New { bean_missing } => {
            (StatusCode::CREATED, Json(json!({ "id": id, "created": true, "bean_missing": bean_missing }))).into_response()
        }
        pull_store::Created::Again => Json(json!({ "id": id, "created": false })).into_response(),
    })
}

async fn hubs(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    let hubs = pull.hubs().await?;
    let mut out = Vec::new();
    for h in hubs {
        let target = match &h.pick_bean_id {
            Some(b) => pull.bean(b).await.ok().map(|b| b.row.target_g),
            None => None,
        };
        out.push(json!({
            "id": h.id, "name": h.name, "online": pull.hub_online(&h.id) || h.last_seen_at.is_some_and(|t| now() - t < 60),
            "last_seen_at": h.last_seen_at, "version": h.version, "tz": h.tz,
            "pick": h.pick_bean_id.as_ref().map(|b| json!({ "bean_id": b, "target_g": target, "at": h.pick_at, "by": h.pick_by, "seen_at": h.pick_seen_at })),
        }));
    }
    Ok(Json(json!({ "hubs": out })))
}

#[derive(Deserialize)]
struct PickBody {
    bean_id: Option<String>,
}

async fn pick(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, Json(b): Json<PickBody>) -> Result<Json<Value>, ApiError> {
    pull.pick(&id, b.bean_id.as_deref(), Some(&d.id)).await?;
    Ok(Json(json!({ "ok": true })))
}
