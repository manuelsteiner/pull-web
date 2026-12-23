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
        .route("/shots/manual", axum::routing::post(create_manual_shot))
        .route("/shots/match", get(match_shots))
        .route("/runs/match", get(match_runs))
        .route("/shots/{id}", get(shot).patch(edit_shot))
        .route("/shots/{id}/curve", get(shot_curve))
        .route("/hubs", get(hubs))
        .route("/hubs/{id}/pick", put(pick))
        .route("/pair", axum::routing::post(pair))
        .route("/login", axum::routing::post(login))
        .route("/changes", get(changes))
        .route("/events", get(events))
}

#[derive(Deserialize)]
struct PairBody {
    code: String,
    name: Option<String>,
    app_version: Option<String>,
    platform: Option<String>,
}

/// "iphone", "watch" or "ipad"; checked before a device is made.
fn platform(p: &Option<String>) -> Result<Option<&str>, ApiError> {
    match p.as_deref() {
        None => Ok(None),
        Some(p @ ("iphone" | "watch" | "ipad")) => Ok(Some(p)),
        Some(_) => Err(ApiError::bad("platform is \"iphone\", \"watch\" or \"ipad\".")),
    }
}

/// A phone pairs with a code from the web (Settings → Pair a phone).
async fn pair(State(pull): State<Pull>, Json(b): Json<PairBody>) -> Result<Response, ApiError> {
    let plat = platform(&b.platform)?;
    match pull.pair(&b.code, b.name.as_deref().unwrap_or("Phone"), b.app_version.as_deref()).await {
        Ok((d, token)) => {
            if let Some(p) = plat {
                pull.store().set_device_platform(&d.id, p).await.map_err(pull_service::Error::from)?;
            }
            Ok((StatusCode::CREATED, Json(json!({ "device_id": d.id, "name": d.name, "platform": plat, "token": token }))).into_response())
        }
        Err(pull_service::Error::Unauthorized) => Err(ApiError::unauthorized("That code is wrong, used or expired. Make a new one on the web.")),
        Err(pull_service::Error::Conflict(m)) => Err(ApiError(StatusCode::TOO_MANY_REQUESTS, m)),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
    name: Option<String>,
    app_version: Option<String>,
    platform: Option<String>,
}

/// The app signs in with the owner's username and password; the answer is
/// the phone's own token, as from pairing.
async fn login(State(pull): State<Pull>, Json(b): Json<LoginBody>) -> Result<Response, ApiError> {
    let plat = platform(&b.platform)?;
    match pull.sign_in_phone(&b.username, &b.password, b.name.as_deref().unwrap_or("Phone"), b.app_version.as_deref()).await {
        Ok((d, token)) => {
            if let Some(p) = plat {
                pull.store().set_device_platform(&d.id, p).await.map_err(pull_service::Error::from)?;
            }
            Ok((StatusCode::CREATED, Json(json!({ "device_id": d.id, "name": d.name, "platform": plat, "token": token }))).into_response())
        }
        Err(pull_service::Error::Unauthorized) => Err(ApiError::unauthorized("That username and password don't match.")),
        Err(pull_service::Error::Conflict(m)) => Err(ApiError(StatusCode::TOO_MANY_REQUESTS, m)),
        Err(e) => Err(e.into()),
    }
}

#[derive(Deserialize)]
struct ChangesQuery {
    since: Option<i64>,
    limit: Option<i64>,
    include: Option<u8>,
}

/// What changed since a sequence number (the phone's offline cache).
async fn changes(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<ChangesQuery>) -> Result<Json<Value>, ApiError> {
    let limit = q.limit.unwrap_or(500).clamp(1, 1000);
    let (list, last) = pull.changes_since(q.since.unwrap_or(0).max(0), limit).await?;
    let more = list.len() as i64 == limit;
    let next = list.last().map(|c| c.seq).unwrap_or(last.max(q.since.unwrap_or(0)));
    let mut out = Vec::with_capacity(list.len());
    for c in &list {
        let mut v = json!({ "seq": c.seq, "entity": c.entity, "id": c.entity_id, "op": c.op, "at": c.at, "device_id": c.device_id });
        if q.include == Some(1) && c.op == "upsert" {
            v["data"] = match c.entity.as_str() {
                "bean" => pull.bean(&c.entity_id).await.map(|b| bean_json(&b)).unwrap_or(Value::Null),
                "brew" => pull.brew(&c.entity_id).await.map(|s| crate::brews_api::brew_json(&s)).unwrap_or(Value::Null),
                "brewer" => pull.brewer(&c.entity_id).await.map(|w| crate::brews_api::brewer_json(&w)).unwrap_or(Value::Null),
                "kettle" => pull.kettle(&c.entity_id).await.map(|k| crate::brews_api::kettle_json(&k)).unwrap_or(Value::Null),
                "recipe" => pull.recipe(&c.entity_id).await.map(|r| crate::brews_api::recipe_json(&r)).unwrap_or(Value::Null),
                "roaster" => pull.roaster(&c.entity_id).await.map(|r| json!({ "id": r.id, "name": r.name, "url": r.url })).unwrap_or(Value::Null),
                "prep_tool" => pull.prep_tool(&c.entity_id).await.map(|t| prep_tool_json(&t)).unwrap_or(Value::Null),
                "grinder" => pull.grinder(&c.entity_id).await.map(|g| grinder_json(&g)).unwrap_or(Value::Null),
                "image" => pull
                    .image(&c.entity_id)
                    .await
                    .map(|i| json!({ "id": i.id, "bean_id": i.bean_id, "role": i.role, "url": format!("/files/{}?v={}", i.id, &i.sha256[..12]) }))
                    .unwrap_or(Value::Null),
                _ => Value::Null,
            };
        }
        out.push(v);
    }
    Ok(Json(json!({ "changes": out, "next": next, "more": more })))
}

/// Live events for the phone. `id` is the latest change seq; after a
/// reconnect, `GET /changes?since=<id>` fills the gap.
async fn events(State(pull): State<Pull>, _: ClientAuth) -> Response {
    use std::{convert::Infallible, time::Duration};
    use pull_service::Event;
    let mut rx = pull.subscribe();
    let (tx, body) = tokio::sync::mpsc::channel::<Result<bytes::Bytes, Infallible>>(16);
    tokio::spawn(async move {
        let _ = tx.send(Ok(bytes::Bytes::from_static(b"retry: 3000\n\n"))).await;
        loop {
            let msg = tokio::select! {
                ev = rx.recv() => match ev {
                    Ok(ev) => {
                        let (name, data) = match ev {
                            Event::BeanChanged(id) => ("bean.changed", json!({ "id": id })),
                            Event::ShotCreated(id) => ("shot.created", pull.shot(&id).await.map(|s| shot_json(&s)).unwrap_or(json!({ "id": id }))),
                            Event::ShotChanged(id) => match pull.shot(&id).await {
                                Ok(s) if s.deleted_at.is_some() => ("shot.deleted", json!({ "id": id })),
                                Ok(s) => ("shot.changed", shot_json(&s)),
                                Err(_) => ("shot.deleted", json!({ "id": id })),
                            },
                            Event::PickChanged(h) => ("pick.changed", json!({ "hub_id": h })),
                            Event::PickSeen(h) => ("pick.seen", json!({ "hub_id": h })),
                            Event::HubOnline(h, on) => ("hub.online", json!({ "hub_id": h, "online": on })),
                            // Never the token: the app fetches it again.
                            Event::MachineChanged(id) => ("machine.changed", json!({ "id": id })),
                            Event::HubLogs(h) => ("hub.logs", json!({ "hub_id": h })),
                            // Filter brews: never "shot.*", the app before brews ignores these.
                            Event::BrewChanged(id) => match pull.brew(&id).await {
                                Ok(b) if b.deleted_at.is_none() => ("brew.changed", crate::brews_api::brew_json(&b)),
                                _ => ("brew.deleted", json!({ "id": id })),
                            },
                            Event::GearChanged => ("gear.changed", json!({})),
                        };
                        let seq = pull.store().last_change_seq().await.unwrap_or(0);
                        format!("id: {seq}\nevent: {name}\ndata: {data}\n\n")
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => "event: resync\ndata: {}\n\n".to_owned(),
                    Err(_) => break,
                },
                _ = tokio::time::sleep(Duration::from_secs(15)) => ": ping\n\n".to_owned(),
            };
            if tx.send(Ok(bytes::Bytes::from(msg))).await.is_err() {
                break;
            }
        }
    });
    let mut r = Response::new(axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(body)));
    r.headers_mut().insert(header::CONTENT_TYPE, axum::http::HeaderValue::from_static("text/event-stream"));
    r.headers_mut().insert(header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-cache"));
    r
}

pub struct ClientAuth(pub Device);

impl FromRequestParts<Pull> for ClientAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, pull: &Pull) -> Result<Self, ApiError> {
        Self::authenticate(parts, pull, false).await
    }
}

impl ClientAuth {
    async fn authenticate(parts: &mut Parts, pull: &Pull, allow_care_hub: bool) -> Result<Self, ApiError> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .map(str::trim)
            .ok_or_else(|| ApiError::unauthorized("unauthorized"))?;
        if let Some(d) = pull.device_by_token(token).await? {
            if d.kind() == DeviceKind::Phone {
                // A sync can make several requests in quick succession.
                if d.last_seen_at.is_none_or(|seen| now().saturating_sub(seen) >= 30)
                    && let Err(error) = pull.store().touch_device(&d.id, None).await
                {
                    tracing::warn!(device_id = %d.id, %error, "could not record app activity");
                }
                return Ok(ClientAuth(d));
            }
            // Only the controller extractor enables hub tokens on this API.
            if allow_care_hub && d.kind() == DeviceKind::Hub {
                return Ok(ClientAuth(d));
            }
        }
        // API keys: exactly the route's scopes.
        let Some(key) = pull.store().api_key_by_token(token).await.map_err(pull_service::Error::from)? else {
            return Err(ApiError::unauthorized("unauthorized"));
        };
        let path = parts.extensions.get::<axum::extract::OriginalUri>().map(|u| u.0.path().to_owned()).unwrap_or_else(|| parts.uri.path().to_owned());
        let path = path.strip_prefix("/api/v1").unwrap_or(&path).to_owned();
        match access(&parts.method, &path) {
            Access::Any => {}
            Access::Phone => {
                let message = if allow_care_hub {
                    "Only paired apps and hubs can record care runs."
                } else {
                    "Only the PULL app can do this; API keys can't."
                };
                return Err(ApiError(StatusCode::FORBIDDEN, message.into()));
            }
            Access::Scopes(needed) => {
                if let Some(missing) = needed.iter().find(|s| !key.has(s)) {
                    return Err(ApiError(StatusCode::FORBIDDEN, format!("This key lacks the scope {missing}.")));
                }
            }
        }
        // Edits are attributed to the key (its id, like a device's).
        Ok(ClientAuth(Device { id: key.id, kind: "agent".into(), name: key.name, version: None, platform: None, created_at: key.created_at, last_seen_at: key.last_used_at, revoked_at: None }))
    }
}

pub(crate) struct CareRunAuth(pub Device);

impl FromRequestParts<Pull> for CareRunAuth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, pull: &Pull) -> Result<Self, ApiError> {
        Ok(Self(ClientAuth::authenticate(parts, pull, true).await?.0))
    }
}

/// What a route allows an API key. Anything not listed is the app's alone.
pub(crate) enum Access {
    Any,
    Phone,
    Scopes(&'static [&'static str]),
}

pub(crate) fn access(method: &axum::http::Method, path: &str) -> Access {
    use axum::http::Method;
    let seg: Vec<&str> = path.trim_matches('/').split('/').collect();
    let get = *method == Method::GET;
    match (seg.as_slice(), get) {
        (["me"], true) | (["time-zones"], true) | (["pictures"] | ["pictures", "match"], true) => Access::Any,
        (["beans"] | ["beans", _] | ["beans", _, "photos"] | ["roasters"], true) => Access::Scopes(&["beans:read"]),
        (["beans", ..] | ["images", _] | ["roasters", ..], false) => Access::Scopes(&["beans:write"]),
        (["shots"] | ["shots", "match"] | ["shots", _] | ["shots", _, "curve"] | ["runs", "match"], true) => Access::Scopes(&["shots:read"]),
        (["shots", "manual"], false) if *method == Method::POST => Access::Phone,
        (["shots"] | ["shots", _] | ["shots", _, "delete" | "restore"], false) => Access::Scopes(&["shots:write"]),
        (["prep-tools"] | ["grinders"], true) => Access::Scopes(&["shots:read"]),
        (["brews", ..] | ["brewers", ..] | ["recipes", ..], true) => Access::Scopes(&["shots:read"]),
        (["brews", ..] | ["brewers", ..] | ["recipes", ..], false) => Access::Scopes(&["shots:write"]),
        (["grinders", ..], false) => Access::Scopes(&["shots:write"]),
        (["prep-tools", ..], false) => Access::Scopes(&["shots:write"]),
        (["changes"] | ["events"], true) => Access::Scopes(&["beans:read", "shots:read"]),
        (["hubs"], true) => Access::Scopes(&["hubs:read"]),
        (["hubs", _, "pick"], false) => Access::Scopes(&["hubs:write"]),
        (["hubs", _], false) if *method == Method::PATCH => Access::Scopes(&["hubs:write"]),
        (["hubs", _, "logs"] | ["hubs", _, "logs", _], true) => Access::Scopes(&["logs:read"]),
        (["hubs", _, "logs-request"], false) => Access::Scopes(&["logs:request"]),
        (["hubs", _, "shots"], false) => Access::Scopes(&["shots:write"]),
        (["stats"] | ["stats", "beans", _], true) => Access::Scopes(&["stats:read"]),
        (["machines"] | ["machines", _, "settings"] | ["machines", _, "pre-extraction"], true) => Access::Scopes(&["machine:read"]),
        (["machines", _, "settings" | "pre-extraction" | "backflush" | "wake-ups"] | ["machines", _, "wake-ups", _], false) => Access::Scopes(&["machine:write"]),
        (["machines", _, "care"], true) => Access::Scopes(&["machine:read"]),
        (["machines", _, "care", "runs"], false) if *method == Method::POST => Access::Phone,
        (["machines", _, "care"] | ["machines", _, "care", _], false) => Access::Scopes(&["machine:write"]),
        // Devices, pairing, hub tokens, settings, the BLE token, the La
        // Marzocco login, adding or removing machines: the app only.
        _ => Access::Phone,
    }
}

pub fn bean_json(b: &Bean) -> Value {
    let r = &b.row;
    let left = b.left();
    let img = |id: &Option<String>, sha: &Option<String>| match (id, sha) {
        (Some(id), Some(sha)) => {
            json!({ "id": id, "url": format!("/files/{id}?v={}", &sha[..12]) })
        }
        _ => Value::Null,
    };
    let last_brew = b.last_brew().map(|l| {
        json!({ "id": l.id, "at": l.at, "method": l.method, "brewer": l.brewer, "dose_dg": l.dose_dg, "water_dg": l.water_dg, "grind": l.grind })
    });
    let mut v = json!({
        // `origin` is the line to show (the bag's own, else country and
        // process); `origin_own` the bag's own, "" when it follows.
        "id": r.id, "name": r.name, "origin": r.origin_line(), "origin_own": r.origin,
        "country": r.country, "region": r.region, "farm": r.farm, "farmer": r.farmer,
        "variety": r.variety, "processing": r.processing, "elevation": r.elevation,
        "roasting_type": r.roasting_type, "decaffeinated": r.decaffeinated, "rating": r.rating,
        "price": r.price_ct.map(|c| c as f64 / 100.0), "cup_score": r.cup_score_d.map(|d| d as f64 / 10.0),
        "roaster": b.roaster_name.as_ref().map(|n| json!({ "id": r.roaster_id, "name": n })),
        "target_g": r.target_g, "dose_dg": r.dose_dg, "roast_date": r.roast_date, "bag_g": r.bag_g,
        "roast_level": r.roast_level,
        "rest_days": b.rest_window.map(|w| [w.from, w.to]),
        "rest_window": r.rest_from.zip(r.rest_to).map(|(f, t)| [f, t]),
        "freeze": r.frozen_on.as_ref().map(|f| json!({ "from": f, "until": r.thawed_on })),
        "url": r.url, "note": r.note,
        "aromatics": pull_domain::flavour::notes(&r.aromatics),
        "archived_at": r.archived_at,
        "created_at": r.created_at, "updated_at": r.updated_at,
        "last_pulled_at": b.last_pulled_at, "shots": b.shots,
        // Filter brews (Brew mode); the shot fields count espresso only.
        "brews": b.brews, "last_brewed_at": b.last_brewed_at,
        "last_grind": b.last_grind,
        // Same as `last_shot_ds` in /hub/state (one query: BEAN_SELECT).
        "last_shot_ds": b.last_shot_ds,
        // The latest filter brew, for the bean page's filter figures; null
        // without one. `brewer` is its name (null without one).
        "last_brew": last_brew,
        "cover": img(&b.cover_id, &b.cover_sha), "cutout": img(&b.cutout_id, &b.cutout_sha),
    });
    // What's left: `left_text` is the line the screens show; the counts
    // follow how the bag is used (shots, brews or both), each from the bag's
    // own recent doses.
    if let Value::Object(m) = &mut v {
        m.insert("grams_left".into(), json!(left.grams_left_dg.map(|g| g as f64 / 10.0)));
        m.insert("shots_left".into(), json!(left.shots_left));
        m.insert("brews_left".into(), json!(left.brews_left));
        m.insert("left_text".into(), json!(pull_domain::rules::bag_left_text(&left, b.shots, b.brews)));
    }
    v
}

pub fn shot_json(s: &Brew) -> Value {
    json!({
        "id": s.id, "method": s.method,
        "bean": s.bean_id.as_ref().map(|id| json!({ "id": id, "name": s.bean_name, "roaster": s.roaster_name })),
        "started_at": s.started_at, "duration_ds": s.duration_ds, "yield_dg": s.yield_dg, "target_g": s.target_g,
        "source": s.source, "ended": s.ended, "dose_dg": s.dose_dg, "grind": s.grind, "rating": s.rating, "note": s.note,
        "ratio": match (s.yield_dg, s.dose_dg) { (Some(y), Some(d)) if d > 0 => json!((y as f64 / d as f64 * 100.0).round() / 100.0), _ => Value::Null },
        "device": s.device_id.as_ref().map(|id| json!({ "id": id, "name": s.device_name, "kind": s.device_kind, "platform": s.device_platform })),
        "pre_brew": s.pre_brew().map(|(i, o)| json!({ "in": i as f64 / 10.0, "out": o as f64 / 10.0 })),
        "boiler": (s.boiler_current_c.is_some() || s.boiler_target_c.is_some()).then(|| json!({ "current": s.boiler_current_c, "target": s.boiler_target_c })),
        "prep": s.prep(),
        "grinder": s.grinder_id.as_ref().map(|id| json!({ "id": id, "name": s.grinder_name })),
        "machine_id": s.machine_id,
        "machine": s.machine_id.as_ref().map(|id| json!({ "id": id, "name": s.machine_name })),
        "created_at": s.created_at, "updated_at": s.updated_at,
    })
}

/// The weight curve and what was derived from it; 404 without one.
async fn shot_curve(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.shot(&id).await?;
    let c = pull.curve(&id).await?.ok_or_else(|| ApiError::not_found("No curve for this shot."))?;
    let flow = pull_domain::curve::flow_series(&c.points(), c.first_drops_ds.unwrap_or(0));
    Ok(Json(json!({
        "shot_id": c.shot_id,
        "samples": c.points().iter().map(|(t, w)| [*t, *w]).collect::<Vec<_>>(),
        "samples_received": c.n, "samples_total": c.samples_total,
        "algo": c.algo,
        "first_drops_ds": c.first_drops_ds, "mean_flow": c.mean_flow, "peak_flow": c.peak_flow, "end_flow": c.end_flow,
        "prebrew_g": c.prebrew_dg.map(|w| w as f64 / 10.0),
        "from": c.origin,
        "flow": flow.iter().map(|(t, f)| json!([t, f])).collect::<Vec<_>>(),
        "updated_at": c.updated_at,
    })))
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
    Ok(Json(crate::manage::bean_full(&pull, &id).await?))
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

/// `"prep": [{"tool_id": "…", "setting": "4"}, …]` in order; `null` or
/// `[]` clears it.
pub(crate) fn prep_field(b: &serde_json::Map<String, Value>) -> Result<Option<Vec<pull_store::PrepEntry>>, ApiError> {
    #[derive(Deserialize)]
    struct Step {
        tool_id: String,
        #[serde(default)]
        setting: String,
    }
    Ok(patch_field::<Vec<Step>>(b, "prep")?.map(|v| v.unwrap_or_default().into_iter().map(|s| pull_store::PrepEntry { tool: s.tool_id, setting: s.setting }).collect()))
}

pub fn grinder_json(g: &pull_store::Grinder) -> Value {
    json!({ "id": g.id, "name": g.name, "note": g.note, "archived_at": g.archived_at, "default_for_new": g.default_for_new, "shots": g.shots, "created_at": g.created_at, "picture": g.picture, "picture_shown": g.picture_shown() })
}

pub fn prep_tool_json(t: &pull_store::PrepTool) -> Value {
    json!({ "id": t.id, "name": t.name, "setting": t.setting, "note": t.note, "archived_at": t.archived_at, "shots": t.shots, "mode": t.mode, "picture": t.picture, "picture_shown": t.picture_shown() })
}

/// `null` clears, a missing key leaves it.
pub(crate) fn patch_field<T: serde::de::DeserializeOwned>(b: &serde_json::Map<String, Value>, k: &str) -> Result<Option<Option<T>>, ApiError> {
    match b.get(k) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => serde_json::from_value(v.clone()).map(|v| Some(Some(v))).map_err(|_| ApiError::bad(format!("{k} has the wrong type"))),
    }
}

/// `"boiler": {"current", "target"}` replaces both parts (a missing or null
/// part is cleared); `null` clears both; a missing key leaves it. A bad
/// value is a 400, not dropped as on the hub's endpoints.
fn boiler_field(b: &serde_json::Map<String, Value>) -> Result<Option<Option<pull_domain::shot::Boiler>>, ApiError> {
    match b.get("boiler") {
        None => Ok(None),
        Some(v) => pull_domain::shot::boiler_edit(Some(v)).map(Some).map_err(ApiError::bad),
    }
}

async fn edit_shot(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, body: Bytes) -> Result<Json<Value>, ApiError> {
    let v: Value = serde_json::from_slice(&body).map_err(|_| ApiError::bad("Body must be JSON."))?;
    let b = v.as_object().ok_or_else(|| ApiError::bad("Body must be an object."))?;
    let yield_dg = patch_field::<i64>(b, "yield_dg")?;
    if yield_dg.flatten().is_some_and(|y| !(1..=10000).contains(&y)) {
        return Err(ApiError::bad("That weight doesn't look right."));
    }
    let edit = BrewEdit {
        bean_id: patch_field(b, "bean_id")?,
        dose_dg: patch_field(b, "dose_dg")?,
        grind: patch_field::<String>(b, "grind")?.map(Option::unwrap_or_default),
        rating: patch_field(b, "rating")?,
        note: patch_field::<String>(b, "note")?.map(Option::unwrap_or_default),
        yield_dg,
        prep: prep_field(b)?,
        grinder_id: patch_field(b, "grinder_id")?,
        machine_id: patch_field(b, "machine_id")?,
        boiler: boiler_field(b)?,
        ..Default::default()
    };
    let mut out = shot_json(&pull.edit_shot(&id, &edit, Some(&d.id)).await?);
    // A curve only from the device that saved the shot (its owner).
    if b.contains_key("samples") {
        let own = pull.shot(&id).await?.device_id.as_deref() == Some(d.id.as_str());
        let ignored = if own { pull.attach_curve(&id, b).await?.unwrap_or(true) } else { true };
        if own && !ignored {
            out = shot_json(&pull.shot(&id).await?);
        }
        out["samples_ignored"] = json!(ignored);
    }
    Ok(Json(out))
}

#[derive(Deserialize)]
struct ManualShotBody {
    id: String,
    #[serde(flatten)]
    shot: pull_service::HandShot,
}

async fn create_manual_shot(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(v): Json<Value>) -> Result<Response, ApiError> {
    if d.kind() != DeviceKind::Phone {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only the app can do this.".into()));
    }
    let boiler = pull_domain::shot::boiler_edit(v.get("boiler")).map_err(ApiError::bad)?;
    // `machine_id: null` is "No machine"; missing, the hub picks.
    let no_machine = v.get("machine_id").is_some_and(Value::is_null);
    let mut b: ManualShotBody = serde_json::from_value(v).map_err(|e| ApiError::bad(format!("Body: {e}")))?;
    b.shot.boiler = boiler;
    let (created, mut shot) = pull.add_app_shot_by_hand(b.shot, b.id, d.id.clone()).await?;
    if created && no_machine && shot.machine_id.is_some() {
        shot = pull.edit_shot(&shot.id, &BrewEdit { machine_id: Some(None), ..Default::default() }, Some(&d.id)).await?;
    }
    let status = if created { StatusCode::CREATED } else { StatusCode::OK };
    Ok((status, Json(shot_json(&shot))).into_response())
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
        pre_brew: pull_domain::shot::pre_brew(b.get("pre_brew")).unwrap_or(None),
        boiler: pull_domain::shot::boiler(b.get("boiler")).unwrap_or(None),
        // The machine the app pulled on; missing, the hub picks.
        machine_id: b.get("machine_id").and_then(Value::as_str).map(str::to_owned),
    };
    let created = pull.store().create_brew(&new).await.map_err(pull_service::Error::from)?;
    if matches!(created, pull_store::Created::New { .. }) {
        pull.expire_picks().await;
    }
    // A repeat with another device's id never gets here (409 from the store).
    let ignored = pull.attach_curve(id, b).await?;
    pull.attach_pending_runs(id).await?;
    let (status, mut out) = match created {
        pull_store::Created::New { bean_missing } => (StatusCode::CREATED, json!({ "id": id, "created": true, "bean_missing": bean_missing })),
        pull_store::Created::Again => (StatusCode::OK, json!({ "id": id, "created": false })),
    };
    if let Some(i) = ignored {
        out["samples_ignored"] = json!(i);
    }
    Ok((status, Json(out)).into_response())
}

#[derive(Deserialize)]
struct RunsQuery {
    started_at: i64,
    window_s: Option<i64>,
}

/// Runs a hub saw but didn't start, not yet attached, that started near
/// `started_at`: for an app that lost the shot's time (the watch slept).
async fn match_runs(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<RunsQuery>) -> Result<Json<Value>, ApiError> {
    let runs = pull.runs_near(q.started_at, q.window_s.unwrap_or(5)).await?;
    Ok(Json(json!({ "runs": runs.iter().map(|r| json!({
        "id": r.id, "hub_id": r.hub_id, "started_at": r.started_at, "duration_ds": r.duration_ds,
        "yield_dg": r.yield_dg, "ended": r.ended, "samples_received": r.n, "samples_total": r.samples_total,
    })).collect::<Vec<_>>() })))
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
            "last_seen_at": h.last_seen_at, "version": h.version, "tz": h.tz, "logs_wanted": h.logs_wanted,
            "machine_id": h.machine_id,
            "battery": h.battery_at.map(|at| json!({ "percent": h.battery_percent, "power": h.power, "at": at })),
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
