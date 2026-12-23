//! `/api/v1`, the rest of what the web pages can do, so a phone app never
//! needs the browser: beans (write), photos and cutouts, roasters, shot
//! deletes, hubs and devices, pairing codes, the time zone, stats.
//! Password, passkeys and single sign-on stay on the web: the app signs in
//! with its paired token.

use axum::{
    Json, Router,
    extract::{Multipart, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use pull_service::{DeviceKind, Pull, Summary};
use pull_store::{BeanInput, Image};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    ApiError,
    api::{ClientAuth, bean_json},
};

pub fn router() -> Router<Pull> {
    Router::new()
        .route("/beans", post(create_bean))
        .route("/beans/{id}", axum::routing::patch(update_bean).delete(delete_bean))
        .route("/beans/{id}/rebuy", post(rebuy_bean))
        .route("/beans/{id}/archive", post(archive_bean).delete(unarchive_bean))
        .route("/beans/{id}/photos", get(photos).post(add_photo).patch(order_photos))
        .route("/beans/{id}/cutout", put(set_cutout).delete(delete_cutout))
        .route("/images/{id}", delete(delete_image))
        .route("/roasters", get(roasters).post(create_roaster))
        .route("/roasters/{id}", axum::routing::patch(update_roaster).delete(delete_roaster))
        .route("/shots/{id}/delete", post(delete_shot))
        .route("/shots/{id}/restore", post(restore_shot))
        .route("/hubs", post(create_hub))
        .route("/hubs/{id}", axum::routing::patch(update_hub).delete(remove_hub))
        .route("/hubs/{id}/token", post(hub_token))
        .route("/hubs/{id}/pick", delete(clear_pick))
        .route("/hubs/{id}/logs", get(hub_logs))
        .route("/hubs/{id}/logs-request", post(request_hub_logs))
        .route("/hubs/{id}/shots", delete(delete_hub_shots))
        .route("/hubs/{id}/logs/{log}", get(hub_log))
        .route("/devices", get(devices).post(create_device))
        .route("/devices/{id}", delete(revoke_device))
        .route("/pairing-codes", post(pairing_code))
        .route("/settings", get(settings).patch(update_settings))
        .route("/time-zones", get(time_zones))
        .route("/machines", get(machines).post(create_machine))
        .route("/machines/{id}", axum::routing::patch(update_machine).delete(delete_machine))
        .route("/machines/{id}/ble-token", get(machine_token))
        .route("/machines/{id}/lm-login", put(set_lm_login).delete(remove_lm_login))
        .route("/machines/{id}/pre-extraction", get(get_pre_extraction).put(put_pre_extraction))
        .route("/machines/{id}/lm-policy", post(accept_lm_policy))
        .route("/machines/{id}/settings", get(get_machine_settings).put(put_machine_settings))
        .route("/machines/{id}/backflush", post(start_backflush))
        .route("/machines/{id}/wake-ups", post(add_wake_up))
        .route("/machines/{id}/wake-ups/{schedule}", delete(delete_wake_up))
        .route("/machines/{id}/care", get(get_care).post(post_care).put(put_care_settings))
        .route("/machines/{id}/care/runs", post(post_care_run))
        .route("/machines/{id}/care/{entry}", axum::routing::patch(patch_care).delete(delete_care))
        .route("/grinders", get(grinders).post(create_grinder))
        .route("/grinders/{id}", axum::routing::patch(update_grinder).delete(delete_grinder))
        .route("/pictures", get(pictures))
        .route("/pictures/match", get(picture_match))
        .route("/prep-tools", get(prep_tools).post(create_prep_tool))
        .route("/prep-tools/{id}", axum::routing::patch(update_prep_tool).delete(delete_prep_tool))
        .route("/stats", get(overview))
        .route("/stats/beans/{id}", get(bean_stats))
}

fn body_object(v: &Value) -> Result<&Map<String, Value>, ApiError> {
    v.as_object().ok_or_else(|| ApiError::bad("Body must be a JSON object."))
}

/// `null` clears, a missing key leaves it.
fn field<T: serde::de::DeserializeOwned>(b: &Map<String, Value>, k: &str) -> Result<Option<Option<T>>, ApiError> {
    match b.get(k) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => serde_json::from_value(v.clone()).map(|v| Some(Some(v))).map_err(|_| ApiError::bad(format!("{k} has the wrong type"))),
    }
}

#[derive(serde::Deserialize)]
struct FreezeBody {
    from: String,
    #[serde(default)]
    until: Option<String>,
}

fn bean_input(b: &Map<String, Value>) -> Result<BeanInput, ApiError> {
    Ok(BeanInput {
        name: field::<String>(b, "name")?.flatten(),
        origin: field::<String>(b, "origin")?.map(Option::unwrap_or_default),
        // The roaster by name; "" or null removes it.
        roaster: field::<String>(b, "roaster")?.map(Option::unwrap_or_default),
        target_g: field::<i64>(b, "target_g")?.flatten(),
        dose_dg: field(b, "dose_dg")?,
        roast_date: field(b, "roast_date")?,
        bag_g: field(b, "bag_g")?,
        url: field(b, "url")?,
        note: field::<String>(b, "note")?.map(Option::unwrap_or_default),
        aromatics: aromatics(b)?,
        country: field::<String>(b, "country")?.map(Option::unwrap_or_default),
        region: field::<String>(b, "region")?.map(Option::unwrap_or_default),
        farm: field::<String>(b, "farm")?.map(Option::unwrap_or_default),
        farmer: field::<String>(b, "farmer")?.map(Option::unwrap_or_default),
        variety: field::<String>(b, "variety")?.map(Option::unwrap_or_default),
        processing: field::<String>(b, "processing")?.map(Option::unwrap_or_default),
        elevation: field::<String>(b, "elevation")?.map(Option::unwrap_or_default),
        roasting_type: field(b, "roasting_type")?,
        decaffeinated: field::<bool>(b, "decaffeinated")?.map(|d| d.unwrap_or(false)),
        rating: field(b, "rating")?,
        // Price in the owner's currency, like 19.9; cup score like 86.5.
        price_ct: scaled(b, "price", 100.0)?,
        cup_score_d: scaled(b, "cup_score", 10.0)?,
        roast_level: field(b, "roast_level")?,
        // The bag's own window `[from, to]`; null goes back to its level's.
        rest_window: field::<[i64; 2]>(b, "rest_window")?.map(|w| w.map(|[f, t]| (f, t))),
        // `{"from": "YYYY-MM-DD", "until": "YYYY-MM-DD" | null}` (until null:
        // still in the freezer); null: never frozen.
        freeze: field::<FreezeBody>(b, "freeze")?.map(|f| f.map(|f| (f.from, f.until))),
    })
}

/// A decimal number stored scaled (cents, tenths); `null` clears it.
fn scaled(b: &Map<String, Value>, k: &str, scale: f64) -> Result<Option<Option<i64>>, ApiError> {
    Ok(match field::<f64>(b, k)? {
        None => None,
        Some(None) => Some(None),
        Some(Some(v)) if v.is_finite() && v >= 0.0 => Some(Some((v * scale).round() as i64)),
        Some(Some(_)) => return Err(ApiError::bad(format!("{k} must be a positive number"))),
    })
}

/// The flavour profile: a list of notes, or one text with commas between
/// them; `null` or `[]` clears it.
fn aromatics(b: &Map<String, Value>) -> Result<Option<String>, ApiError> {
    match b.get("aromatics") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(String::new())),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| v.as_str().ok_or_else(|| ApiError::bad("aromatics must be a list of strings")))
            .collect::<Result<Vec<_>, _>>()
            .map(|v| Some(v.join(", "))),
        Some(_) => Err(ApiError::bad("aromatics must be a list of strings")),
    }
}

/// A bean with its photos and cutout details.
pub(crate) async fn bean_full(pull: &Pull, id: &str) -> Result<Value, ApiError> {
    let b = pull.bean(id).await?;
    let mut v = bean_json(&b);
    let images = pull.images(id).await?;
    v["photos"] = json!(images.iter().filter(|i| i.role == "photo").map(image_json).collect::<Vec<_>>());
    if let Some(c) = images.iter().find(|i| i.role == "cutout") {
        v["cutout"] = image_json(c);
    }
    Ok(v)
}

fn image_json(i: &Image) -> Value {
    json!({
        "id": i.id, "role": i.role, "width": i.width, "height": i.height, "transparent": i.transparent != 0,
        "url": format!("/files/{}?v={}", i.id, &i.sha256[..12]),
    })
}

async fn create_bean(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(v): Json<Value>) -> Result<Response, ApiError> {
    let b = pull.create_bean(&bean_input(body_object(&v)?)?, Some(&d.id)).await?;
    Ok((StatusCode::CREATED, Json(bean_full(&pull, &b.row.id).await?)).into_response())
}

async fn update_bean(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    pull.update_bean(&id, &bean_input(body_object(&v)?)?, Some(&d.id)).await?;
    Ok(Json(bean_full(&pull, &id).await?))
}

async fn delete_bean(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_bean(&id, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
struct RebuyBody {
    roast_date: Option<String>,
}

async fn rebuy_bean(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, body: Option<Json<RebuyBody>>) -> Result<Response, ApiError> {
    let b = pull.rebuy_bean(&id, body.map(|b| b.0).unwrap_or_default().roast_date, Some(&d.id)).await?;
    Ok((StatusCode::CREATED, Json(bean_full(&pull, &b.row.id).await?)).into_response())
}

async fn archive_bean(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.archive_bean(&id, true, Some(&d.id)).await?;
    Ok(Json(bean_full(&pull, &id).await?))
}

async fn unarchive_bean(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.archive_bean(&id, false, Some(&d.id)).await?;
    Ok(Json(bean_full(&pull, &id).await?))
}

async fn photos_json(pull: &Pull, id: &str) -> Result<Json<Value>, ApiError> {
    pull.bean(id).await?;
    let images = pull.images(id).await?;
    Ok(Json(json!({ "photos": images.iter().filter(|i| i.role == "photo").map(image_json).collect::<Vec<_>>() })))
}

async fn photos(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    photos_json(&pull, &id).await
}

/// The first file in a multipart body (field `file`).
async fn file_field(mut m: Multipart) -> Result<Vec<u8>, ApiError> {
    while let Some(f) = m.next_field().await.map_err(|e| ApiError::bad(format!("Bad upload: {e}")))? {
        if f.name() == Some("file") {
            return Ok(f.bytes().await.map_err(|e| ApiError::bad(format!("Bad upload: {e}")))?.to_vec());
        }
    }
    Err(ApiError::bad("Send the image as multipart field \"file\"."))
}

async fn add_photo(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, m: Multipart) -> Result<Response, ApiError> {
    let img = pull.add_image(&id, file_field(m).await?, false).await?;
    Ok((StatusCode::CREATED, Json(image_json(&img))).into_response())
}

#[derive(Deserialize)]
struct OrderBody {
    order: Vec<String>,
}

/// Only the cover (the first id) is kept as an order for now.
async fn order_photos(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Json(b): Json<OrderBody>) -> Result<Json<Value>, ApiError> {
    let first = b.order.first().ok_or_else(|| ApiError::bad("order must list at least the cover"))?;
    if pull.image(first).await?.bean_id != id {
        return Err(ApiError::bad("That photo belongs to another bean."));
    }
    pull.make_cover(first).await?;
    photos_json(&pull, &id).await
}

async fn set_cutout(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, m: Multipart) -> Result<Json<Value>, ApiError> {
    let img = pull.add_image(&id, file_field(m).await?, true).await?;
    let mut v = image_json(&img);
    if img.transparent == 0 {
        v["warning"] = json!("no_transparency");
    }
    Ok(Json(v))
}

async fn delete_cutout(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    let images = pull.images(&id).await?;
    let c = images.iter().find(|i| i.role == "cutout").ok_or_else(|| ApiError::not_found("This bean has no cutout."))?;
    pull.delete_image(&c.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_image(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_image(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn roaster_json(r: &pull_service::Roaster) -> Value {
    json!({ "id": r.id, "name": r.name, "url": r.url })
}

async fn grinders(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({ "grinders": pull.grinders().await?.iter().map(crate::api::grinder_json).collect::<Vec<_>>() })))
}

#[derive(Deserialize)]
struct GrinderBody {
    name: String,
    #[serde(default)]
    note: String,
    picture: Option<String>,
}

async fn create_grinder(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(b): Json<GrinderBody>) -> Result<Response, ApiError> {
    let picture = b.picture.unwrap_or_default();
    pull_domain::pictures::check(pull_domain::pictures::Kind::Grinder, &picture).map_err(|e| ApiError::bad(e.0))?;
    let mut g = pull.add_grinder(&b.name, &b.note, Some(&d.id)).await?;
    if !picture.trim().is_empty() {
        pull.set_picture(pull_domain::pictures::Kind::Grinder, &g.id, &picture, Some(&d.id)).await?;
        g = pull.grinder(&g.id).await?;
    }
    Ok((StatusCode::CREATED, Json(crate::api::grinder_json(&g))).into_response())
}

/// Any of name, note, picture; `archived: true|false`; `default_for_new: true|false`.
async fn update_grinder(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let b = body_object(&v)?;
    let cur = pull.grinder(&id).await?;
    let name = field::<String>(b, "name")?.flatten().unwrap_or(cur.name.clone());
    let note = field::<String>(b, "note")?.map(Option::unwrap_or_default).unwrap_or(cur.note.clone());
    if name != cur.name || note != cur.note {
        pull.edit_grinder(&id, &name, &note, Some(&d.id)).await?;
    }
    if let Some(Some(a)) = field::<bool>(b, "archived")? {
        pull.archive_grinder(&id, a, Some(&d.id)).await?;
    }
    if let Some(k) = field::<String>(b, "picture")? {
        pull.set_picture(pull_domain::pictures::Kind::Grinder, &id, &k.unwrap_or_default(), Some(&d.id)).await?;
    }
    if let Some(Some(def)) = field::<bool>(b, "default_for_new")? {
        pull.set_default_grinder(&id, def, Some(&d.id)).await?;
    }
    Ok(Json(crate::api::grinder_json(&pull.grinder(&id).await?)))
}

/// Only a grinder no shot used (409 otherwise: archive it).
async fn delete_grinder(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_grinder(&id, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The drawings gear can show; the art itself is
/// in the app and in the web pages.
async fn pictures(_: ClientAuth) -> Json<Value> {
    use pull_domain::pictures::{Kind::*, offered};
    let all: Vec<Value> = [Brewer, Machine, Prep, Grinder, Kettle].into_iter().flat_map(offered).map(|p| json!({ "key": p.key, "kind": p.kind.as_str(), "label": p.label })).collect();
    Json(json!({ "pictures": all }))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PictureMatchQuery {
    kind: String,
    name: String,
    note: String,
    /// A machine's.
    model: String,
    /// A brewer's.
    method: String,
    /// A kettle's `kind`, e.g. `stagg_ekg_pro`.
    r#type: String,
}

/// What Automatic draws for a thing with these fields, before it's saved:
/// the same as its `picture_shown` would be.
async fn picture_match(_: ClientAuth, Query(q): Query<PictureMatchQuery>) -> Result<Json<Value>, ApiError> {
    use pull_domain::pictures::{Kind, find, shown};
    let ty = pull_store::KETTLE_KINDS.iter().find(|(id, _)| *id == q.r#type).map_or("", |(_, label)| label);
    let (kind, texts, method) = match q.kind.as_str() {
        "brewer" => (Kind::Brewer, vec![q.name.as_str()], Some(q.method.as_str())),
        "machine" => (Kind::Machine, vec![q.model.as_str(), &q.name], None),
        "prep" => (Kind::Prep, vec![q.name.as_str(), &q.note], None),
        "grinder" => (Kind::Grinder, vec![q.name.as_str(), &q.note], None),
        "kettle" => (Kind::Kettle, vec![ty, &q.name, &q.note], None),
        _ => return Err(ApiError::bad("kind is brewer, machine, prep, grinder or kettle")),
    };
    let key = shown(kind, None, &texts, method);
    Ok(Json(json!({ "key": key, "label": find(kind, key).map(|p| p.label) })))
}

#[derive(Deserialize, Default)]
struct PrepToolsQuery {
    /// `espresso`, `filter` or `all` (the default).
    mode: Option<String>,
}

/// Every tool with its `mode`; `?mode=espresso` or `?mode=filter` narrows
/// to the tools offered there (`both` counts for each).
async fn prep_tools(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<PrepToolsQuery>) -> Result<Json<Value>, ApiError> {
    let keep: fn(&pull_store::PrepTool) -> bool = match q.mode.as_deref() {
        None | Some("all") => |_| true,
        Some("espresso") => pull_store::PrepTool::for_espresso,
        Some("filter") => pull_store::PrepTool::for_filter,
        Some(_) => return Err(ApiError::bad("mode is espresso, filter or all")),
    };
    Ok(Json(json!({ "prep_tools": pull.prep_tools().await?.iter().filter(|t| keep(t)).map(crate::api::prep_tool_json).collect::<Vec<_>>() })))
}

#[derive(Deserialize)]
struct PrepToolBody {
    name: String,
    #[serde(default)]
    setting: String,
    #[serde(default)]
    note: String,
    mode: Option<String>,
    picture: Option<String>,
}

async fn create_prep_tool(State(pull): State<Pull>, _: ClientAuth, Json(b): Json<PrepToolBody>) -> Result<Response, ApiError> {
    let picture = b.picture.unwrap_or_default();
    pull_domain::pictures::check(pull_domain::pictures::Kind::Prep, &picture).map_err(|e| ApiError::bad(e.0))?;
    let mut t = pull.add_prep_tool(&b.name, &b.setting, &b.note).await?;
    if let Some(m) = b.mode.as_deref().filter(|m| *m != "espresso") {
        t = pull.set_prep_tool_mode(&t.id, m).await?;
    }
    if !picture.trim().is_empty() {
        pull.set_picture(pull_domain::pictures::Kind::Prep, &t.id, &picture, None).await?;
        t = pull.prep_tool(&t.id).await?;
    }
    Ok((StatusCode::CREATED, Json(crate::api::prep_tool_json(&t))).into_response())
}

/// Any of name, setting, note, picture; `archived: true|false` puts it away or back.
async fn update_prep_tool(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let b = body_object(&v)?;
    let cur = pull.prep_tool(&id).await?;
    let text = |k: &str, cur: &str| -> Result<String, ApiError> { Ok(field::<String>(b, k)?.map(Option::unwrap_or_default).unwrap_or_else(|| cur.to_owned())) };
    let (name, setting, note) = (text("name", &cur.name)?, text("setting", &cur.setting)?, text("note", &cur.note)?);
    if (name.as_str(), setting.as_str(), note.as_str()) != (cur.name.as_str(), cur.setting.as_str(), cur.note.as_str()) {
        pull.edit_prep_tool(&id, &name, &setting, &note).await?;
    }
    if let Some(Some(a)) = field::<bool>(b, "archived")? {
        pull.archive_prep_tool(&id, a).await?;
    }
    if let Some(Some(m)) = field::<String>(b, "mode")? {
        pull.set_prep_tool_mode(&id, &m).await?;
    }
    if let Some(k) = field::<String>(b, "picture")? {
        pull.set_picture(pull_domain::pictures::Kind::Prep, &id, &k.unwrap_or_default(), None).await?;
    }
    Ok(Json(crate::api::prep_tool_json(&pull.prep_tool(&id).await?)))
}

/// Only a tool no shot used (409 otherwise: archive it).
async fn delete_prep_tool(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_prep_tool(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn roasters(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({ "roasters": pull.roasters().await?.iter().map(roaster_json).collect::<Vec<_>>() })))
}

#[derive(Deserialize)]
struct RoasterBody {
    name: String,
    url: Option<String>,
}

async fn create_roaster(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(b): Json<RoasterBody>) -> Result<Response, ApiError> {
    let r = pull.create_roaster(&b.name, b.url.as_deref(), Some(&d.id)).await?;
    Ok((StatusCode::CREATED, Json(roaster_json(&r))).into_response())
}

async fn update_roaster(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let b = body_object(&v)?;
    let name = field::<String>(b, "name")?.flatten();
    let url = field::<String>(b, "url")?;
    let r = pull.update_roaster(&id, name.as_deref(), url.as_ref().map(|u| u.as_deref()), Some(&d.id)).await?;
    Ok(Json(roaster_json(&r)))
}

async fn delete_roaster(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_roaster(&id, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_shot(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.delete_shot(&id, false, Some(&d.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn restore_shot(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.delete_shot(&id, true, Some(&d.id)).await?;
    Ok(Json(crate::api::shot_json(&pull.shot(&id).await?)))
}

#[derive(Deserialize)]
struct HubBody {
    name: String,
    /// IANA name, like "Europe/Vienna".
    time_zone: String,
}

async fn create_hub(State(pull): State<Pull>, _: ClientAuth, Json(b): Json<HubBody>) -> Result<Response, ApiError> {
    let (d, token) = pull.create_hub_in(&b.name, &b.time_zone).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": d.id, "name": d.name, "token": token }))).into_response())
}

async fn update_hub(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let b = body_object(&v)?;
    let h = pull.hub(&id).await?;
    if let Some(Some(name)) = field::<String>(b, "name")? {
        pull.rename_device(&h.id, &name).await?;
    }
    if let Some(Some(zone)) = field::<String>(b, "time_zone")? {
        pull.set_hub_zone(&h.id, &zone).await?;
    }
    // null: the only machine, if there is one.
    if let Some(m) = field::<String>(b, "machine_id")? {
        pull.set_hub_machine(&h.id, m.as_deref().filter(|m| !m.is_empty())).await?;
    }
    let h = pull.hub(&id).await?;
    Ok(Json(json!({ "id": h.id, "name": h.name, "time_zone": h.tz_name, "tz": h.tz, "machine_id": h.machine_id })))
}

async fn remove_hub(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.hub(&id).await?;
    pull.revoke_device(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn hub_token(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.hub(&id).await?;
    Ok(Json(json!({ "token": pull.rotate_token(&id).await? })))
}

async fn clear_pick(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.pick(&id, None, Some(&d.id)).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn devices(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    let list: Vec<Value> = pull
        .devices()
        .await?
        .into_iter()
        .filter(|d| d.revoked_at.is_none())
        .map(|d| json!({ "id": d.id, "kind": d.kind, "name": d.name, "platform": d.platform, "version": d.version, "created_at": d.created_at, "last_seen_at": d.last_seen_at }))
        .collect();
    Ok(Json(json!({ "devices": list })))
}

#[derive(Deserialize)]
struct DeviceBody {
    name: String,
    /// "phone" or "agent".
    kind: String,
}

async fn create_device(State(pull): State<Pull>, _: ClientAuth, Json(b): Json<DeviceBody>) -> Result<Response, ApiError> {
    let kind = match b.kind.as_str() {
        "phone" => DeviceKind::Phone,
        "agent" => {
            return Err(ApiError::bad("Assistants and scripts use API keys now (Settings → API keys), with only the scopes they need."));
        }
        _ => {
            return Err(ApiError::bad("kind is \"phone\" (hubs: POST /hubs; scripts: an API key)."));
        }
    };
    let (d, token) = pull.create_device(kind, &b.name).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": d.id, "kind": d.kind, "name": d.name, "token": token }))).into_response())
}

async fn revoke_device(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    pull.revoke_device(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A code to pair another phone (what Settings → Pair a phone shows).
async fn pairing_code(State(pull): State<Pull>, _: ClientAuth) -> Result<Response, ApiError> {
    let (code, expires_at) = pull.new_pairing_code().await?;
    Ok((StatusCode::CREATED, Json(json!({ "code": code, "expires_at": expires_at }))).into_response())
}

async fn settings_json(pull: &Pull) -> Result<Value, ApiError> {
    Ok(json!({ "time_zone": pull.time_zone().await, "rest_windows": pull.rest_windows().await?.to_json() }))
}

async fn settings(State(pull): State<Pull>, _: ClientAuth) -> Result<Json<Value>, ApiError> {
    Ok(Json(settings_json(&pull).await?))
}

/// `time_zone`; `rest_windows` `{"light": [10, 21], …}` (any of the
/// degrees), or null to reset all three to the suggested values.
async fn update_settings(State(pull): State<Pull>, _: ClientAuth, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let b = body_object(&v)?;
    if let Some(Some(z)) = field::<String>(b, "time_zone")? {
        pull.set_time_zone(&z).await?;
    }
    match b.get("rest_windows") {
        None => {}
        Some(Value::Null) => pull.set_rest_windows(&pull_domain::roast::Windows::default()).await?,
        Some(Value::Object(m)) => {
            let mut w = pull.rest_windows().await?;
            for (k, v) in m {
                if !pull_domain::roast::is_level(k) {
                    return Err(ApiError::bad(format!("unknown roast level {k}")));
                }
                let [f, t]: [i64; 2] = serde_json::from_value(v.clone()).map_err(|_| ApiError::bad("a window is [from, to] in whole days"))?;
                pull_domain::roast::check_window(f, t).map_err(|e| ApiError::bad(e.0))?;
                w.set(k, (f, t));
            }
            pull.set_rest_windows(&w).await?;
        }
        Some(_) => return Err(ApiError::bad("rest_windows must be an object or null")),
    }
    Ok(Json(settings_json(&pull).await?))
}

/// The time zones to pick from: IANA name, city, region.
async fn time_zones(_: ClientAuth) -> Json<Value> {
    let list: Vec<Value> = pull_domain::zone::ZONES
        .iter()
        .map(|(name, _)| json!({ "name": name, "city": pull_domain::zone::city(name), "region": pull_domain::zone::region(name) }))
        .collect();
    Json(json!({ "time_zones": list }))
}

fn flow_json(f: &pull_service::FlowSummary) -> Value {
    json!({ "curves": f.curves, "first_drops_s": f.first_drops_s, "drops_to_stop_s": f.drops_to_stop_s, "mean_flow": f.mean_flow, "peak_flow": f.peak_flow })
}

fn summary_json(s: &Summary) -> Value {
    json!({
        "shots": s.shots, "time_s": s.time_s, "ratio": s.ratio, "rating": s.rating, "rated": s.rated,
        "grind": s.grind.map(|(a, b)| json!({ "min": a, "max": b })),
    })
}

/// Machines are the owner's phones' business only: an assistant token gets a 403.
fn phone_only(d: &pull_service::Device) -> Result<(), ApiError> {
    if d.kind() == DeviceKind::Phone { Ok(()) } else { Err(ApiError(StatusCode::FORBIDDEN, "Only the app can do this.".into())) }
}

/// A machine without its token: lists never carry it.
/// For a phone. Keys get [`machine_json_for`] without the La Marzocco login.
fn machine_json(m: &pull_service::Machine) -> Value {
    json!({ "id": m.id, "name": m.name, "model": m.model, "serial": m.serial, "has_ble_token": m.ble_token.is_some(), "token_set_at": m.token_set_at,
            "lm_username": m.lm_username, "pre_extraction": pull_service::pre_extraction_view(m), "cloud": pull_service::machine_cloud_view(m),
            "note": m.note, "archived_at": m.archived_at, "shots": m.shots, "picture": m.picture, "picture_shown": m.picture_shown(),
            "created_at": m.created_at, "updated_at": m.updated_at })
}

fn machine_input(b: &Map<String, Value>) -> Result<pull_service::MachineInput, ApiError> {
    Ok(pull_service::MachineInput {
        name: field::<String>(b, "name")?.map(Option::unwrap_or_default),
        model: field::<String>(b, "model")?.map(Option::unwrap_or_default),
        serial: field::<String>(b, "serial")?.map(Option::unwrap_or_default),
        ble_token: field::<String>(b, "ble_token")?,
        note: field::<String>(b, "note")?.map(Option::unwrap_or_default),
        archived: field::<bool>(b, "archived")?.flatten(),
        picture: field::<String>(b, "picture")?.map(Option::unwrap_or_default),
    })
}

fn care_json(e: &pull_service::CareEntry) -> Value {
    json!({ "id": e.id, "kind": e.kind, "at": e.at, "source": e.source, "device": e.device_name, "cycles": e.cycles, "duration_s": e.duration_s, "note": e.note })
}

/// The due state and the log, newest first (`?limit=`, default 50).
async fn get_care(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Query(q): Query<std::collections::HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    let m = pull.machine(&id).await?;
    let limit = q.get("limit").and_then(|l| l.parse().ok()).unwrap_or(50).clamp(1, 500);
    let log = pull.care_log(&id, limit).await?;
    Ok(Json(json!({
        "unit": m.care_unit, "backflush_every": m.backflush_every, "detergent_every": m.detergent_every,
        "due": pull.care_state(&m).await?,
        "log": log.iter().map(care_json).collect::<Vec<_>>(),
    })))
}

/// `{"kind", "at"?, "note"?}`: something done by hand.
async fn post_care(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Response, ApiError> {
    let b = body_object(&v)?;
    let kind = b.get("kind").and_then(Value::as_str).ok_or_else(|| ApiError::bad("kind is required"))?;
    let at = b.get("at").and_then(Value::as_i64).unwrap_or_else(pull_service::now).min(pull_service::now());
    let note = b.get("note").and_then(Value::as_str).unwrap_or("").to_owned();
    let phone = d.kind() == pull_service::DeviceKind::Phone;
    let source = if phone { "app" } else { "web" };
    let r = pull.log_care(&pull_service::NewCare { id: None, machine_id: id, kind: kind.to_owned(), at, source: source.into(), device_id: phone.then(|| d.id.clone()), cycles: None, duration_s: None, note }).await?;
    let (pull_service::CareAdded::New(cid) | pull_service::CareAdded::Again(cid)) = r;
    Ok((StatusCode::CREATED, Json(json!({ "id": cid }))).into_response())
}

#[derive(Deserialize)]
struct CareRunBody {
    id: String,
    kind: String,
    at: Option<i64>,
    cycles: i64,
    duration_s: i64,
}

/// Save a completed ShotStopper cleaning run from the controller that started it.
async fn post_care_run(State(pull): State<Pull>, crate::api::CareRunAuth(d): crate::api::CareRunAuth, Path(machine_id): Path<String>, Json(run): Json<CareRunBody>) -> Result<Response, ApiError> {
    if d.kind() == pull_service::DeviceKind::Hub && pull.hub_care_machine(&d.id).await? != machine_id {
        return Err(ApiError(StatusCode::FORBIDDEN, "This hub does not control that machine.".into()));
    }
    if !(1..=10).contains(&run.cycles) || !(1..=3600).contains(&run.duration_s) {
        return Err(ApiError::bad("cycles must be 1 to 10 and duration_s 1 to 3600"));
    }
    let result = pull.record_care_run(&d, machine_id, pull_service::CareRun {
        id: run.id,
        kind: run.kind,
        at: run.at,
        cycles: Some(run.cycles),
        duration_s: Some(run.duration_s),
    }).await?;
    let (status, id) = match result {
        pull_service::CareAdded::New(id) => (StatusCode::CREATED, id),
        pull_service::CareAdded::Again(id) => (StatusCode::OK, id),
    };
    Ok((status, Json(json!({ "id": id }))).into_response())
}

/// `{"unit": "shots"|"days", "backflush_every": n|null, "detergent_every": n|null}`
async fn put_care_settings(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let b = body_object(&v)?;
    let unit = b.get("unit").and_then(Value::as_str).ok_or_else(|| ApiError::bad("unit is required"))?;
    let every = |k: &str| field::<i64>(b, k).map(Option::flatten);
    pull.set_care_settings(&id, unit, every("backflush_every")?, every("detergent_every")?).await?;
    let m = pull.machine(&id).await?;
    Ok(Json(json!({ "unit": m.care_unit, "backflush_every": m.backflush_every, "detergent_every": m.detergent_every, "due": pull.care_state(&m).await? })))
}

/// `{"kind"?, "note"?}`
async fn patch_care(State(pull): State<Pull>, _: ClientAuth, Path((id, entry)): Path<(String, String)>, Json(v): Json<Value>) -> Result<StatusCode, ApiError> {
    let b = body_object(&v)?;
    let cur = pull.care_log(&id, 500).await?.into_iter().find(|e| e.id == entry).ok_or_else(|| ApiError::not_found("No such entry."))?;
    let kind = b.get("kind").and_then(Value::as_str).unwrap_or(&cur.kind);
    let note = b.get("note").and_then(Value::as_str).unwrap_or(&cur.note);
    pull.edit_care(&id, &entry, kind, note).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_care(State(pull): State<Pull>, _: ClientAuth, Path((id, entry)): Path<(String, String)>) -> Result<StatusCode, ApiError> {
    pull.delete_care(&id, &entry).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn machines(State(pull): State<Pull>, ClientAuth(d): ClientAuth) -> Result<Json<Value>, ApiError> {
    // Keys reach this only with machine:read (api::access), and never see
    // the La Marzocco login.
    let phone = d.kind() == pull_service::DeviceKind::Phone;
    Ok(Json(json!(pull.machines().await?.iter().map(|m| {
        let mut v = machine_json(m);
        if !phone && let Some(o) = v.as_object_mut() {
            o.remove("lm_username");
        }
        v
    }).collect::<Vec<_>>())))
}

async fn create_machine(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Json(v): Json<Value>) -> Result<Response, ApiError> {
    phone_only(&d)?;
    let m = pull.create_machine(&machine_input(body_object(&v)?)?).await?;
    Ok((StatusCode::CREATED, Json(machine_json(&m))).into_response())
}

async fn update_machine(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    phone_only(&d)?;
    Ok(Json(machine_json(&pull.update_machine(&id, &machine_input(body_object(&v)?)?).await?)))
}

async fn delete_machine(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    phone_only(&d)?;
    pull.delete_machine(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The secret itself, on its own path so nothing else ever carries it.
async fn machine_token(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<Response, ApiError> {
    phone_only(&d)?;
    let m = pull.machine(&id).await?;
    let mut r = Json(json!({ "id": m.id, "ble_token": m.ble_token, "token_set_at": m.token_set_at })).into_response();
    r.headers_mut().insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-store"));
    Ok(r)
}

#[derive(Deserialize)]
struct LmLoginBody {
    username: String,
    password: String,
}

/// The La Marzocco login: write-only (the password is never sent back).
async fn set_lm_login(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>, Json(b): Json<LmLoginBody>) -> Result<Json<Value>, ApiError> {
    phone_only(&d)?;
    pull.set_lm_login(&id, Some((&b.username, &b.password))).await?;
    Ok(Json(machine_json(&pull.machine(&id).await?)))
}

async fn remove_lm_login(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<StatusCode, ApiError> {
    phone_only(&d)?;
    pull.set_lm_login(&id, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Read again from La Marzocco now.
async fn get_pre_extraction(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Response, ApiError> {
    // Keys reach this only with the right scope (api::access).
    let _ = pull.refresh_pre_extraction(&id).await;
    let m = pull.machine(&id).await?;
    Ok(Json(pull_service::pre_extraction_view(&m)).into_response())
}

async fn put_pre_extraction(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, body: axum::body::Bytes) -> Result<Response, ApiError> {
    // Keys reach this only with the right scope (api::access).
    let change = match crate::hub::pre_change(&body) {
        Ok(c) => c,
        Err(e) => return Ok(crate::hub::pre_error(e)),
    };
    Ok(match pull.set_pre_extraction(&id, &change).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => crate::hub::pre_error(e),
    })
}

async fn accept_lm_policy(State(pull): State<Pull>, ClientAuth(d): ClientAuth, Path(id): Path<String>) -> Result<Response, ApiError> {
    phone_only(&d)?;
    Ok(match pull.accept_lm_policy(&id).await {
        Ok(()) => Json(pull_service::pre_extraction_view(&pull.machine(&id).await?)).into_response(),
        Err(e) => crate::hub::pre_error(e),
    })
}

#[derive(Deserialize)]
struct FreshQuery {
    #[serde(default)]
    fresh: bool,
}

/// What La Marzocco last reported (`?fresh=true` reads it now, details too).
async fn get_machine_settings(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Query(q): Query<FreshQuery>) -> Result<Response, ApiError> {
    // Keys reach this only with the right scope (api::access).
    if q.fresh {
        let _ = pull.refresh_machine(&id, true).await;
    }
    Ok(Json(pull_service::machine_cloud_view(&pull.machine(&id).await?)).into_response())
}

fn cloud_answer(r: Result<Value, pull_service::PreError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => crate::hub::pre_error(e),
    }
}

async fn put_machine_settings(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, body: axum::body::Bytes) -> Result<Response, ApiError> {
    // Keys reach this only with the right scope (api::access).
    let change: pull_service::MachineChange = match serde_json::from_slice(&body) {
        Ok(c) => c,
        Err(e) => {
            return Ok(crate::hub::pre_error(pull_service::PreError::Invalid("range", format!("Not a settings change: {e}"))));
        }
    };
    Ok(cloud_answer(pull.set_machine_settings(&id, &change).await))
}

async fn start_backflush(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Response, ApiError> {
    // Keys reach this only with the right scope (api::access).
    Ok(cloud_answer(pull.start_backflush(&id).await))
}

async fn add_wake_up(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, body: axum::body::Bytes) -> Result<Response, ApiError> {
    // Keys reach this only with the right scope (api::access).
    let w: pull_service::WakeUp = match serde_json::from_slice(&body) {
        Ok(w) => w,
        Err(e) => {
            return Ok(crate::hub::pre_error(pull_service::PreError::Invalid("range", format!("Not a schedule: {e}"))));
        }
    };
    Ok(cloud_answer(pull.add_wake_up(&id, &w).await))
}

async fn delete_wake_up(State(pull): State<Pull>, _: ClientAuth, Path((id, schedule)): Path<(String, String)>) -> Result<Response, ApiError> {
    // Keys reach this only with the right scope (api::access).
    Ok(cloud_answer(pull.delete_wake_up(&id, &schedule).await))
}

#[derive(Deserialize)]
struct RangeQuery {
    /// Unix seconds, both ends included; the shot's start (else receipt) time.
    from: i64,
    to: i64,
}

/// Delete a hub's shots in a time range for good (bench soak runs);
/// `shots:write`. Its logs stay.
async fn delete_hub_shots(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>, Query(q): Query<RangeQuery>) -> Result<Json<Value>, ApiError> {
    let n = pull.delete_hub_shots(&id, q.from, q.to).await?;
    Ok(Json(json!({ "deleted": n })))
}

fn log_json(l: &pull_service::HubLog) -> Value {
    json!({ "id": l.id, "reason": l.reason, "build": l.build, "uptime_ms": l.uptime_ms, "size": l.size, "created_at": l.created_at, "seen_at": l.seen_at })
}

/// A hub's log uploads, newest first (`logs:read`).
async fn hub_logs(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    pull.store().hub(&id).await.map_err(pull_service::Error::from)?;
    let logs = pull.store().hub_logs(&id).await.map_err(pull_service::Error::from)?;
    Ok(Json(json!({ "logs": logs.iter().map(log_json).collect::<Vec<_>>() })))
}

/// "Get logs" from a script (`logs:request`): the hub uploads its current
/// log at its next `/hub/state` (at once over SSE when awake, else at its
/// next wake). An open request stays the one open request: asking again
/// keeps its time. `202 {"hub_id", "requested_at", "already_open"}`.
async fn request_hub_logs(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Response, ApiError> {
    let hub = pull.store().hub(&id).await.map_err(pull_service::Error::from)?;
    let (at, open) = match hub.logs_wanted {
        Some(at) => (at, true),
        None => {
            pull.want_hub_logs(&id).await?;
            (pull.store().hub(&id).await.map_err(pull_service::Error::from)?.logs_wanted.unwrap_or_else(pull_service::now), false)
        }
    };
    Ok((StatusCode::ACCEPTED, Json(json!({ "hub_id": id, "requested_at": at, "already_open": open }))).into_response())
}

/// One upload with its text (reading it doesn't mark a crash seen: that's
/// for the person opening it on the web).
async fn hub_log(State(pull): State<Pull>, _: ClientAuth, Path((id, log)): Path<(String, String)>) -> Result<Json<Value>, ApiError> {
    match pull.store().hub_log(&log).await.map_err(pull_service::Error::from)? {
        Some((l, text)) if l.hub_id == id => {
            let mut v = log_json(&l);
            v["text"] = json!(text);
            Ok(Json(v))
        }
        _ => Err(ApiError::not_found("No such log.")),
    }
}

#[derive(Deserialize)]
struct OverviewQuery {
    /// The last N days, today included; absent for everything.
    days: Option<i64>,
}

/// The stats page: every bag over a range.
async fn overview(State(pull): State<Pull>, _: ClientAuth, Query(q): Query<OverviewQuery>) -> Result<Json<Value>, ApiError> {
    let tz = pull.local_tz().await;
    let o = pull.overview(q.days.map(|d| d.clamp(1, 36_500)), &tz).await?;
    let f = pull.brew_overview(q.days.map(|d| d.clamp(1, 36_500)), &tz).await?;
    let brew_summary = |s: &pull_service::BrewSummary| json!({ "brews": s.brews, "rated": s.rated, "rating": s.rating, "ratio": s.ratio.map(|r| (r * 10.0).round() / 10.0), "duration_ds": s.time_ds, "coffee_g": s.coffee_g, "water_g": s.water_g });
    let gear = |l: &[pull_service::GearLine]| l.iter().map(|g| json!({ "id": g.id, "name": g.name, "summary": brew_summary(&g.summary) })).collect::<Vec<_>>();
    let date = |d: i64| {
        let (y, m, dd) = pull_domain::rules::civil_from_days(d);
        format!("{y:04}-{m:02}-{dd:02}")
    };
    Ok(Json(json!({
        "from": date(o.from_day), "to": date(o.to_day),
        "summary": summary_json(&o.summary),
        "flow": flow_json(&o.flow),
        "coffee_g": o.coffee_g, "days_with_shots": o.days_with_shots,
        "period": if o.monthly { "month" } else { "week" },
        "periods": o.periods.iter().map(|p| json!({ "start": date(p.start_day), "shots": p.shots })).collect::<Vec<_>>(),
        "hours": o.hours,
        "days_off_roast": o.ages.iter().map(|a| json!({ "from": a.from, "to": a.to, "summary": summary_json(&a.summary), "flow": flow_json(&a.flow) })).collect::<Vec<_>>(),
        "beans": o.beans.iter().map(|b| json!({ "bean_id": b.bean.as_ref().map(|x| x.row.id.clone()), "name": b.name, "last_at": b.last_at, "summary": summary_json(&b.summary) })).collect::<Vec<_>>(),
        // Filter brews (Brew mode); everything above is espresso.
        // `beans`' ids are the bags'; `periods` count brews in `brews`.
        "filter": {
            "summary": brew_summary(&f.summary), "brewers": gear(&f.brewers), "methods": gear(&f.methods), "recipes": gear(&f.recipes),
            "beans": gear(&f.beans),
            "period": if f.monthly { "month" } else { "week" },
            "periods": f.periods.iter().map(|p| json!({ "start": date(p.start_day), "brews": p.shots })).collect::<Vec<_>>(),
            "hours": f.hours,
        },
    })))
}

/// The bean page's dial-in numbers.
async fn bean_stats(State(pull): State<Pull>, _: ClientAuth, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    let b = pull.bean(&id).await?;
    let tz = pull.local_tz().await;
    let s = pull.bean_stats(&b, &tz).await?;
    let dial_in = |setups: &[pull_service::Setup]| -> Vec<Value> {
        setups
            .iter()
            .map(|x| {
                let points: Vec<Value> = x
                    .points
                    .iter()
                    .map(|p| json!({ "id": p.id, "at": p.at, "grind": p.grind, "grind_text": p.grind_text, "duration_ds": p.duration_ds, "rating": p.rating, "drawdown_ds": p.drawdown_ds }))
                    .collect();
                json!({ "label": x.label, "shared": x.shared, "selected": x.selected, "points": points })
            })
            .collect()
    };
    Ok(Json(json!({
        "summary": summary_json(&s.summary),
        "flow": flow_json(&s.flow),
        "days": s.days.iter().map(|d| json!({ "days_off_roast": d.days_off_roast, "summary": summary_json(&d.summary), "flow": flow_json(&d.flow) })).collect::<Vec<_>>(),
        "previous": s.previous.as_ref().map(|(pb, ps, pf)| json!({ "bean_id": pb.row.id, "roast_date": pb.row.roast_date, "summary": summary_json(ps), "flow": flow_json(pf) })),
        "points": s.shots.iter().map(|x| json!({ "id": x.id, "at": x.when(), "time_s": x.duration_ds as f64 / 10.0, "grind": x.grind, "rating": x.rating })).collect::<Vec<_>>(),
        "dial_in": { "espresso": dial_in(&s.dial_in), "filter": dial_in(&s.dial_in_filter) },
    })))
}
