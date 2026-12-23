//! `/api/v1/brews`, `/brewers`, `/recipes`, `/kettles`: filter brews next to espresso
//! (docs/api.md, "Brews"). `/shots` stays espresso only; `/brews` lists
//! both, and its writes are for filter brews (shots keep `/shots`).

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use pull_service::{DeviceKind, Pull};
use pull_store::{Brew, BrewEdit, BrewMode, BrewQuery, NewFilterBrew};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::ApiError;
use crate::api::{ClientAuth, patch_field, prep_field, shot_json};

pub fn router() -> Router<Pull> {
    Router::new()
        .route("/brews", get(brews).post(create_brew))
        .route("/brews/defaults", get(defaults))
        .route("/brews/{id}", get(brew).patch(edit_brew))
        .route("/brews/{id}/curve", get(brew_curve))
        .route("/brews/{id}/delete", post(delete_brew))
        .route("/brews/{id}/restore", post(restore_brew))
        .route("/brewers", get(brewers).post(create_brewer))
        .route("/brewers/{id}", get(brewer).patch(update_brewer).delete(delete_brewer))
        .route("/recipes", get(recipes).post(create_recipe))
        .route("/recipes/{id}", get(recipe).patch(update_recipe).delete(delete_recipe))
        .route("/kettles", get(kettles).post(create_kettle))
        .route("/kettles/{id}", get(kettle).patch(update_kettle).delete(delete_kettle))
        .route("/kettles/{id}/status", get(kettle_status))
        .route("/kettles/{id}/target", axum::routing::put(kettle_target))
        .route("/kettles/{id}/heat", post(kettle_heat))
        .route("/kettles/{id}/off", post(kettle_off))
        .route("/kettles/{id}/settings", get(kettle_settings).put(kettle_put_settings))
}

/// A shot or a filter brew: the shot fields (`shot_json`) plus `mode`
/// ("pull" or "brew") and the filter fields (null on a shot).
pub fn brew_json(s: &Brew) -> Value {
    let mut v = shot_json(s);
    let filter = !s.is_shot();
    v["mode"] = json!(if filter { "brew" } else { "pull" });
    v["brewer"] = s.brewer_id.as_ref().map(|id| json!({ "id": id, "name": s.brewer_name })).unwrap_or(Value::Null);
    v["water_dg"] = json!(s.water_dg);
    v["water_temp_c"] = json!(s.water_temp_c);
    v["kettle"] = s.kettle_id.as_ref().map(|id| json!({ "id": id, "name": s.kettle_name })).unwrap_or(Value::Null);
    v["recipe"] = s.recipe_id.as_ref().map(|id| json!({ "id": id, "name": s.recipe_name })).unwrap_or(Value::Null);
    v["recipe_text"] = json!(s.recipe);
    if filter {
        // Water to coffee (16.0 for 1:16), not yield to dose.
        v["ratio"] = json!(pull_domain::brew::water_ratio(s.water_dg, s.dose_dg).map(|r| (r * 100.0).round() / 100.0));
    }
    v
}

pub fn brewer_json(w: &pull_store::Brewer) -> Value {
    json!({ "id": w.id, "name": w.name, "method": w.method, "method_label": w.method().label(), "note": w.note, "archived_at": w.archived_at, "brews": w.brews, "created_at": w.created_at, "picture": w.picture, "picture_shown": w.picture_shown() })
}

pub fn kettle_json(k: &pull_store::Kettle) -> Value {
    json!({
        "id": k.id, "name": k.name, "kind": k.kind, "kind_label": k.kind_label(), "smart": k.smart(), "address": k.address,
        "note": k.note, "default": k.default_for_new, "archived_at": k.archived_at, "brews": k.brews, "created_at": k.created_at, "picture": k.picture, "picture_shown": k.picture_shown(),
    })
}

pub fn kettle_status_json(s: &pull_service::KettleStatus) -> Value {
    json!({
        "state": s.state, "state_label": s.state.label(), "mode": s.mode, "temp_c": s.temp_c.map(|t| (t * 10.0).round() / 10.0),
        "target_c": s.target_c.map(|t| (t * 10.0).round() / 10.0), "pending_target_c": s.pending_target_c, "at": s.at, "error": s.error,
    })
}

pub fn recipe_json(r: &pull_store::Recipe) -> Value {
    let cues: Vec<Value> = pull_domain::brew::cues(&r.text).iter().map(|c| json!({ "at_s": c.at_s, "to_g": c.to_g, "text": c.text })).collect();
    json!({
        "id": r.id, "name": r.name, "method": r.method, "dose_dg": r.dose_dg, "water_dg": r.water_dg,
        "water_temp_c": r.water_temp_c, "text": r.text, "cues": cues, "source_url": r.source_url,
        "archived_at": r.archived_at, "brews": r.brews, "created_at": r.created_at, "updated_at": r.updated_at,
    })
}

fn object(body: &Bytes) -> Result<Map<String, Value>, ApiError> {
    match serde_json::from_slice::<Value>(body).map_err(|_| ApiError::bad("Body must be JSON."))? {
        Value::Object(m) => Ok(m),
        _ => Err(ApiError::bad("Body must be an object.")),
    }
}

#[derive(Deserialize)]
struct BrewsQuery {
    /// `all` (default), `pull` or `brew`.
    mode: Option<String>,
    bean_id: Option<String>,
    brewer_id: Option<String>,
    before: Option<String>,
    limit: Option<i64>,
}

async fn brews(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<BrewsQuery>) -> Result<Json<Value>, ApiError> {
    let mode = match q.mode.as_deref() {
        None => BrewMode::All,
        Some(m) => BrewMode::parse(m).ok_or_else(|| ApiError::bad("mode is all, pull or brew"))?,
    };
    let before = match q.before.as_deref() {
        Some(c) => {
            let (w, id) = c.split_once(':').ok_or_else(|| ApiError::bad("before must be a cursor from a previous page"))?;
            Some((w.parse().map_err(|_| ApiError::bad("bad cursor"))?, id.to_owned()))
        }
        None => None,
    };
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let list = pull.brews(&BrewQuery { mode, bean_id: q.bean_id, brewer_id: q.brewer_id, before, limit }).await?;
    let next = (list.len() as i64 == limit).then(|| list.last().map(|s| format!("{}:{}", s.when(), s.id))).flatten();
    Ok(Json(json!({ "brews": list.iter().map(brew_json).collect::<Vec<_>>(), "next": next })))
}

async fn brew(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(brew_json(&pull.brew(&id).await?)))
}

#[derive(Deserialize)]
struct DefaultsQuery {
    bean_id: Option<String>,
    brewer_id: Option<String>,
}

/// What the next filter brew starts from (the carry-over).
async fn defaults(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<DefaultsQuery>) -> Result<Json<Value>, ApiError> {
    let d = pull.brew_defaults(q.bean_id.as_deref(), q.brewer_id.as_deref()).await?;
    Ok(Json(json!({
        "brewer_id": d.brewer_id, "method": d.method, "dose_dg": d.dose_dg, "water_dg": d.water_dg,
        "grinder_id": d.grinder_id, "grind": d.grind, "water_temp_c": d.water_temp_c,
        "recipe_id": d.recipe_id, "recipe_text": d.recipe, "kettle_id": pull.kettle_for_new().await?,
        "prep": d.prep.iter().map(|p| json!({ "tool_id": p.tool, "setting": p.setting })).collect::<Vec<_>>(),
    })))
}

fn opt_str(b: &Map<String, Value>, k: &str) -> Result<Option<String>, ApiError> {
    Ok(patch_field::<String>(b, k)?.flatten())
}

/// A filter brew: from the app (`source: "phone"`, its own id, the scale
/// curve) or typed in by an assistant. Fields left out take the carry-over.
async fn create_brew(State(pull): State<Pull>, ClientAuth(d): ClientAuth, body: Bytes) -> Result<Response, ApiError> {
    let b = object(&body)?;
    let phone = d.kind() == DeviceKind::Phone;
    let source = match b.get("source").and_then(Value::as_str) {
        Some("phone") if phone => Some(pull_domain::Source::Phone),
        Some("phone") => {
            return Err(ApiError::bad("Only the app saves brews with source 'phone'."));
        }
        None => None,
        Some(_) => return Err(ApiError::bad("source is 'phone' or left out.")),
    };
    let id = match b.get("id") {
        Some(v) => v.as_str().filter(|s| pull_domain::is_id(s)).ok_or_else(|| ApiError::bad("id must be 15 characters [a-z0-9]."))?.to_owned(),
        None if phone => return Err(ApiError::bad("id is required.")),
        None => pull_domain::new_id(),
    };
    let int = |k: &str| patch_field::<i64>(&b, k).map(Option::flatten);
    let new = NewFilterBrew {
        id: id.clone(),
        device_id: Some(d.id.clone()),
        source,
        method: opt_str(&b, "method")?,
        brewer_id: opt_str(&b, "brewer_id")?,
        kettle_id: patch_field(&b, "kettle_id")?,
        bean_id: opt_str(&b, "bean_id")?,
        started_at: int("started_at")?,
        duration_ds: int("duration_ds")?.ok_or_else(|| ApiError::bad("duration_ds is required."))?,
        water_dg: int("water_dg")?,
        dose_dg: int("dose_dg")?,
        yield_dg: int("yield_dg")?,
        grinder_id: patch_field(&b, "grinder_id")?,
        grind: opt_str(&b, "grind")?,
        water_temp_c: patch_field::<f64>(&b, "water_temp_c")?.flatten(),
        recipe_id: patch_field(&b, "recipe_id")?,
        recipe: opt_str(&b, "recipe_text")?,
        prep: prep_field(&b)?,
        rating: int("rating")?,
        note: opt_str(&b, "note")?,
    };
    let (created, _) = pull.add_filter_brew(&new).await?;
    // The curve only from the device saving the brew (it is always its owner here).
    let ignored = if b.contains_key("samples") { pull.attach_brew_curve(&id, &b).await? } else { None };
    let status = if matches!(created, pull_store::Created::New { .. }) { StatusCode::CREATED } else { StatusCode::OK };
    let mut out = brew_json(&pull.filter_brew(&id).await?);
    out["created"] = json!(status == StatusCode::CREATED);
    if let Some(i) = ignored {
        out["samples_ignored"] = json!(i);
    }
    Ok((status, Json(out)).into_response())
}

/// A filter brew's fields; a missing key leaves it, `null` clears it.
/// Shots are edited at `/shots/{id}`.
async fn edit_brew(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, body: Bytes) -> Result<Json<Value>, ApiError> {
    let b = object(&body)?;
    let cur = pull.filter_brew(&id).await?;
    let edit = BrewEdit {
        bean_id: patch_field(&b, "bean_id")?,
        dose_dg: patch_field(&b, "dose_dg")?,
        grind: patch_field::<String>(&b, "grind")?.map(Option::unwrap_or_default),
        rating: patch_field(&b, "rating")?,
        note: patch_field::<String>(&b, "note")?.map(Option::unwrap_or_default),
        yield_dg: patch_field(&b, "yield_dg")?,
        prep: prep_field(&b)?,
        grinder_id: patch_field(&b, "grinder_id")?,
        machine_id: None,
        boiler: None,
        method: opt_str(&b, "method")?,
        brewer_id: patch_field(&b, "brewer_id")?,
        kettle_id: patch_field(&b, "kettle_id")?,
        water_dg: patch_field(&b, "water_dg")?,
        water_temp_c: patch_field(&b, "water_temp_c")?,
        recipe_id: patch_field(&b, "recipe_id")?,
        recipe: patch_field::<String>(&b, "recipe_text")?.map(Option::unwrap_or_default),
        started_at: patch_field::<i64>(&b, "started_at")?.flatten(),
        duration_ds: patch_field::<i64>(&b, "duration_ds")?.flatten(),
    };
    let mut out = brew_json(&pull.edit_filter_brew(&id, &edit, Some(&d.id)).await?);
    if b.contains_key("samples") || b.contains_key("marks") {
        let own = cur.device_id.as_deref() == Some(d.id.as_str());
        let ignored = if own { pull.attach_brew_curve(&id, &b).await?.unwrap_or(false) } else { true };
        out["samples_ignored"] = json!(ignored);
    }
    Ok(Json(out))
}

async fn delete_brew(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_filter_brew(&id, false, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn restore_brew(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.delete_filter_brew(&id, true, Some(&d.id)).await?;
    Ok(Json(brew_json(&pull.filter_brew(&id).await?)))
}

/// A brew's scale curve, the taps, and what the curve says; 404 without
/// one. A shot's curve is at `/shots/{id}/curve`.
async fn brew_curve(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    let b = pull.filter_brew(&id).await?;
    let c = pull.curve(&id).await?.ok_or_else(|| ApiError::not_found("No curve for this brew."))?;
    let points = c.points();
    let f = pull_domain::brew::facts(&points, b.duration_ds);
    let flow = pull_domain::curve::flow_series(&points, 0);
    Ok(Json(json!({
        "brew_id": c.shot_id,
        "samples": points.iter().map(|(t, w)| [*t, *w]).collect::<Vec<_>>(),
        "samples_received": c.n, "samples_total": c.samples_total,
        "marks": c.marks().iter().map(|(t, k)| json!([t, k])).collect::<Vec<_>>(),
        "pours": f.pours.iter().map(|p| json!({ "start_ds": p.start_ds, "end_ds": p.end_ds, "from_dg": p.from_dg, "to_dg": p.to_dg })).collect::<Vec<_>>(),
        "bloom": f.bloom.map(|(s, w)| json!({ "s": s, "water_dg": w })),
        "drawdown_ds": f.drawdown_ds,
        "pour_rate": f.pour_rate, "peak_rate": f.peak_rate,
        "flow": flow.iter().map(|(t, r)| json!([t, r])).collect::<Vec<_>>(),
        "updated_at": c.updated_at,
    })))
}

// --- Brewers ---------------------------------------------------------------

async fn brewers(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({ "brewers": pull.brewers().await?.iter().map(brewer_json).collect::<Vec<_>>() })))
}

async fn brewer(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(brewer_json(&pull.brewer(&id).await?)))
}

#[derive(Deserialize)]
struct BrewerBody {
    name: String,
    method: String,
    #[serde(default)]
    note: String,
    picture: Option<String>,
}

async fn create_brewer(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(b): Json<BrewerBody>) -> Result<Response, ApiError> {
    let picture = b.picture.unwrap_or_default();
    pull_domain::pictures::check(pull_domain::pictures::Kind::Brewer, &picture).map_err(|e| ApiError::bad(e.0))?;
    let mut w = pull.add_brewer(&b.name, &b.method, &b.note, Some(&d.id)).await?;
    if !picture.trim().is_empty() {
        pull.set_picture(pull_domain::pictures::Kind::Brewer, &w.id, &picture, Some(&d.id)).await?;
        w = pull.brewer(&w.id).await?;
    }
    Ok((StatusCode::CREATED, Json(brewer_json(&w))).into_response())
}

/// Any of name, method, note, picture; `archived: true|false`.
async fn update_brewer(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, body: Bytes) -> Result<Json<Value>, ApiError> {
    let b = object(&body)?;
    let cur = pull.brewer(&id).await?;
    let name = opt_str(&b, "name")?.unwrap_or(cur.name.clone());
    let method = opt_str(&b, "method")?.unwrap_or(cur.method.clone());
    let note = patch_field::<String>(&b, "note")?.map(Option::unwrap_or_default).unwrap_or(cur.note.clone());
    if name != cur.name || method != cur.method || note != cur.note {
        pull.edit_brewer(&id, &name, &method, &note, Some(&d.id)).await?;
    }
    if let Some(Some(a)) = patch_field::<bool>(&b, "archived")? {
        pull.archive_brewer(&id, a, Some(&d.id)).await?;
    }
    if let Some(k) = patch_field::<String>(&b, "picture")? {
        pull.set_picture(pull_domain::pictures::Kind::Brewer, &id, &k.unwrap_or_default(), Some(&d.id)).await?;
    }
    Ok(Json(brewer_json(&pull.brewer(&id).await?)))
}

/// Only a brewer no brew used (409 otherwise: archive it).
async fn delete_brewer(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_brewer(&id, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Kettles ---------------------------------------------------------------

async fn kettles(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({ "kettles": pull.kettles().await?.iter().map(kettle_json).collect::<Vec<_>>() })))
}

async fn kettle(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(kettle_json(&pull.kettle(&id).await?)))
}

#[derive(Deserialize)]
struct KettleBody {
    name: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    address: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    default: Option<bool>,
    picture: Option<String>,
}

async fn create_kettle(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(b): Json<KettleBody>) -> Result<Response, ApiError> {
    let picture = b.picture.unwrap_or_default();
    pull_domain::pictures::check(pull_domain::pictures::Kind::Kettle, &picture).map_err(|e| ApiError::bad(e.0))?;
    let k = pull.add_kettle(&pull_store::KettleInput { name: b.name, kind: b.kind, address: b.address, note: b.note }, Some(&d.id)).await?;
    if let Some(def) = b.default {
        pull.set_default_kettle(&k.id, def, Some(&d.id)).await?;
    }
    if !picture.trim().is_empty() {
        pull.set_picture(pull_domain::pictures::Kind::Kettle, &k.id, &picture, Some(&d.id)).await?;
    }
    Ok((StatusCode::CREATED, Json(kettle_json(&pull.kettle(&k.id).await?))).into_response())
}

/// Any of name, kind (null: plain), address, note, picture; `default` and
/// `archived` true|false.
async fn update_kettle(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, body: Bytes) -> Result<Json<Value>, ApiError> {
    let b = object(&body)?;
    let cur = pull.kettle(&id).await?;
    let input = pull_store::KettleInput {
        name: opt_str(&b, "name")?.unwrap_or(cur.name.clone()),
        kind: patch_field::<String>(&b, "kind")?.unwrap_or(cur.kind.clone()),
        address: patch_field::<String>(&b, "address")?.map(Option::unwrap_or_default).unwrap_or(cur.address.clone()),
        note: patch_field::<String>(&b, "note")?.map(Option::unwrap_or_default).unwrap_or(cur.note.clone()),
    };
    if input.name != cur.name || input.kind != cur.kind || input.address != cur.address || input.note != cur.note {
        pull.edit_kettle(&id, &input, Some(&d.id)).await?;
    }
    if let Some(Some(a)) = patch_field::<bool>(&b, "archived")? {
        pull.archive_kettle(&id, a, Some(&d.id)).await?;
    }
    if let Some(k) = patch_field::<String>(&b, "picture")? {
        pull.set_picture(pull_domain::pictures::Kind::Kettle, &id, &k.unwrap_or_default(), Some(&d.id)).await?;
    }
    if let Some(Some(def)) = patch_field::<bool>(&b, "default")? {
        pull.set_default_kettle(&id, def, Some(&d.id)).await?;
    }
    Ok(Json(kettle_json(&pull.kettle(&id).await?)))
}

/// Only a kettle no brew used (409 otherwise: archive it).
async fn delete_kettle(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_kettle(&id, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A smart kettle now: state, water and target (a reading at most 1.5 s
/// old). Unreachable is a 200 with `state: "offline"`, not an error.
async fn kettle_status(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(kettle_status_json(&pull.kettle_status(&id).await?)))
}

#[derive(Deserialize)]
struct TargetBody {
    target_c: f64,
}

/// `{"target_c": 92.5}`: 40–100 °C in half degrees.
async fn kettle_target(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Json(b): Json<TargetBody>) -> Result<Json<Value>, ApiError> {
    Ok(Json(kettle_status_json(&pull.kettle_set_target(&id, b.target_c).await?)))
}

/// Switch heating on: only ever on a person's tap.
async fn kettle_heat(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(kettle_status_json(&pull.kettle_power(&id, true).await?)))
}

async fn kettle_off(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(kettle_status_json(&pull.kettle_power(&id, false).await?)))
}

async fn kettle_settings(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(pull.kettle_settings(&id).await?)))
}

/// Any of hold_min (0–60), chime (0–10), pre_boil, altitude_m, celsius, clock_mode (0–2).
async fn kettle_put_settings(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Json(b): Json<pull_service::KettleSettingsPatch>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(pull.kettle_update_settings(&id, &b).await?)))
}

// --- Recipes ---------------------------------------------------------------

async fn recipes(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({ "recipes": pull.recipes().await?.iter().map(recipe_json).collect::<Vec<_>>() })))
}

async fn recipe(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    Ok(Json(recipe_json(&pull.recipe(&id).await?)))
}

#[derive(Deserialize)]
struct RecipeBody {
    name: String,
    method: String,
    dose_dg: Option<i64>,
    water_dg: Option<i64>,
    water_temp_c: Option<f64>,
    #[serde(default)]
    text: String,
    source_url: Option<String>,
}

impl From<RecipeBody> for pull_store::RecipeInput {
    fn from(b: RecipeBody) -> Self {
        Self { name: b.name, method: b.method, dose_dg: b.dose_dg, water_dg: b.water_dg, water_temp_c: b.water_temp_c, text: b.text, source_url: b.source_url }
    }
}

async fn create_recipe(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(b): Json<RecipeBody>) -> Result<Response, ApiError> {
    let r = pull.add_recipe(&b.into(), Some(&d.id)).await?;
    Ok((StatusCode::CREATED, Json(recipe_json(&r))).into_response())
}

/// Any field; a missing key leaves it, `null` clears an optional one;
/// `archived: true|false`.
async fn update_recipe(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, body: Bytes) -> Result<Json<Value>, ApiError> {
    let b = object(&body)?;
    let cur = pull.recipe(&id).await?;
    let input = pull_store::RecipeInput {
        name: opt_str(&b, "name")?.unwrap_or(cur.name.clone()),
        method: opt_str(&b, "method")?.unwrap_or(cur.method.clone()),
        dose_dg: patch_field(&b, "dose_dg")?.unwrap_or(cur.dose_dg),
        water_dg: patch_field(&b, "water_dg")?.unwrap_or(cur.water_dg),
        water_temp_c: patch_field(&b, "water_temp_c")?.unwrap_or(cur.water_temp_c),
        text: patch_field::<String>(&b, "text")?.map(Option::unwrap_or_default).unwrap_or(cur.text.clone()),
        source_url: patch_field(&b, "source_url")?.unwrap_or(cur.source_url.clone()),
    };
    let fields = ["name", "method", "dose_dg", "water_dg", "water_temp_c", "text", "source_url"];
    if fields.iter().any(|k| b.contains_key(*k)) {
        pull.edit_recipe(&id, &input, Some(&d.id)).await?;
    }
    if let Some(Some(a)) = patch_field::<bool>(&b, "archived")? {
        pull.archive_recipe(&id, a, Some(&d.id)).await?;
    }
    Ok(Json(recipe_json(&pull.recipe(&id).await?)))
}

/// Brews keep the recipe text they were made with.
async fn delete_recipe(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_recipe(&id, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}
