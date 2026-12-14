//! `/api/v1` additions: pairing a phone, the change feed, live events.

use std::time::Duration;

use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use pull_service::Pull;
use pull_store::{BeanInput, Store};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn setup() -> (Router, Pull) {
    let store = Store::memory().await.unwrap();
    let pull = Pull::new(store, pull_media::Files::new(std::env::temp_dir().join(format!("pull-api-test-{}", pull_domain::new_id()))));
    (pull_http::router(pull.clone()), pull)
}

async fn call(app: &Router, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> (u16, Value) {
    let mut r = Request::builder().method(method).uri(path);
    if let Some(t) = token {
        r = r.header("Authorization", format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => r.header("Content-Type", "application/json").body(Body::from(b.to_string())).unwrap(),
        None => r.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn pairing_works_once() {
    let (app, pull) = setup().await;
    let (code, _) = pull.new_pairing_code().await.unwrap();
    assert_eq!(code.len(), 9);
    assert_eq!(call(&app, "POST", "/api/v1/pair", None, Some(json!({"code": "AAAA-BBBB"}))).await.0, 401);
    // Typed loosely: lower case, no dash.
    let loose = code.replace('-', " ").to_lowercase();
    let (s, b) = call(&app, "POST", "/api/v1/pair", None, Some(json!({"code": loose, "name": "Test phone", "app_version": "0.1.0"}))).await;
    assert_eq!(s, 201, "{b}");
    let token = b["token"].as_str().unwrap().to_owned();
    assert!(pull.pairing_code_used(&code).await.unwrap());
    let (s, me) = call(&app, "GET", "/api/v1/me", Some(&token), None).await;
    assert_eq!(s, 200);
    assert_eq!(me["kind"], "phone");
    assert_eq!(me["name"], "Test phone");
    // Once only.
    assert_eq!(call(&app, "POST", "/api/v1/pair", None, Some(json!({"code": code}))).await.0, 401);
}

#[tokio::test]
async fn fetching_shots_records_app_activity() {
    let (app, pull) = setup().await;
    let (device, token) = pull.create_device(pull_service::DeviceKind::Phone, "iPhone").await.unwrap();
    assert_eq!(device.last_seen_at, None);

    let before = pull_service::now();
    assert_eq!(call(&app, "GET", "/api/v1/shots", Some(&token), None).await.0, 200);
    let seen = pull.store().device(&device.id).await.unwrap().last_seen_at.unwrap();
    assert!((before..=pull_service::now()).contains(&seen));
}

#[tokio::test]
async fn guessing_pairing_codes_is_cut_off() {
    let (app, pull) = setup().await;
    let (code, _) = pull.new_pairing_code().await.unwrap();
    for _ in 0..20 {
        assert_eq!(call(&app, "POST", "/api/v1/pair", None, Some(json!({"code": "AAAA-BBBB"}))).await.0, 401);
    }
    // Even the right code waits now.
    assert_eq!(call(&app, "POST", "/api/v1/pair", None, Some(json!({"code": code}))).await.0, 429);
}

#[tokio::test]
async fn change_feed() {
    let (app, pull) = setup().await;
    let (_, token) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (s, empty) = call(&app, "GET", "/api/v1/changes?since=0", Some(&token), None).await;
    assert_eq!(s, 200);
    assert_eq!(empty["changes"], json!([]));

    let b = pull.create_bean(&BeanInput { name: Some("Kigeyo".into()), roaster: Some("Hill & Valley".into()), ..Default::default() }, None).await.unwrap();
    pull.update_bean(&b.row.id, &BeanInput { origin: Some("Rwanda, washed".into()), ..Default::default() }, None).await.unwrap();
    let (_, all) = call(&app, "GET", "/api/v1/changes?since=0&include=1", Some(&token), None).await;
    let list = all["changes"].as_array().unwrap();
    // The bean shows once (its latest change), next to its roaster.
    let beans: Vec<&Value> = list.iter().filter(|c| c["entity"] == "bean").collect();
    assert_eq!(beans.len(), 1);
    assert_eq!(beans[0]["data"]["origin"], "Rwanda, washed");
    assert!(list.iter().any(|c| c["entity"] == "roaster" && c["data"]["name"] == "Hill & Valley"));
    let next = all["next"].as_i64().unwrap();
    assert_eq!(all["more"], false);

    pull.delete_bean(&b.row.id, None).await.unwrap();
    let (_, later) = call(&app, "GET", &format!("/api/v1/changes?since={next}"), Some(&token), None).await;
    assert_eq!(later["changes"][0]["op"], "delete");
    assert_eq!(later["changes"][0]["id"], b.row.id.as_str());

    // Paging.
    let (_, page) = call(&app, "GET", "/api/v1/changes?since=0&limit=1", Some(&token), None).await;
    assert_eq!(page["more"], true);
    assert_eq!(call(&app, "GET", "/api/v1/changes", None, None).await.0, 401);
}

#[tokio::test]
async fn events_stream_named_events() {
    let (app, pull) = setup().await;
    let (_, token) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let res = app.clone().oneshot(Request::get("/api/v1/events").header("Authorization", format!("Bearer {token}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status().as_u16(), 200);
    assert_eq!(res.headers()["content-type"], "text/event-stream");
    let mut body = res.into_body();
    let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
    assert!(String::from_utf8_lossy(&first).starts_with("retry: 3000"));
    let p = pull.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        p.create_bean(&BeanInput { name: Some("Hartume".into()), ..Default::default() }, None).await.unwrap();
    });
    let ev = tokio::time::timeout(Duration::from_secs(2), body.frame()).await.unwrap().unwrap().unwrap().into_data().unwrap();
    let text = String::from_utf8_lossy(&ev);
    assert!(text.contains("event: bean.changed"), "{text}");
    assert!(text.starts_with("id: "), "{text}");
}

async fn multipart(app: &Router, method: &str, path: &str, token: &str, png: &[u8]) -> (u16, Value) {
    let boundary = "XpullX";
    let mut body = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    body.extend_from_slice(png);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn png(w: u32, h: u32, alpha: u8) -> Vec<u8> {
    let mut out = Vec::new();
    image::RgbaImage::from_pixel(w, h, image::Rgba([120, 80, 40, alpha])).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

/// Everything the web pages do, through the API.
#[tokio::test]
async fn the_app_can_do_what_the_web_does() {
    let (app, pull) = setup().await;
    let (_, t) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let t = t.as_str();

    // Beans: create, edit, clear a field, rebuy, archive, restore.
    let (s, b) = call(&app, "POST", "/api/v1/beans", Some(t), Some(json!({"name": "Kigeyo", "roaster": "Hill & Valley", "origin": "Rwanda, washed", "dose_dg": 185, "roast_date": "2026-11-12"}))).await;
    assert_eq!(s, 201, "{b}");
    assert_eq!(b["roaster"]["name"], "Hill & Valley");
    let id = b["id"].as_str().unwrap().to_owned();
    let (s, u) = call(&app, "PATCH", &format!("/api/v1/beans/{id}"), Some(t), Some(json!({"target_g": 38, "roast_date": null}))).await;
    assert_eq!(s, 200, "{u}");
    assert_eq!(u["target_g"], 38);
    assert_eq!(u["roast_date"], Value::Null);
    assert_eq!(u["origin"], "Rwanda, washed");
    assert_eq!(u["freeze"], Value::Null);
    // A freeze: thawed may be null (still frozen); a rebuy doesn't copy it.
    let (s, u) = call(&app, "PATCH", &format!("/api/v1/beans/{id}"), Some(t), Some(json!({"freeze": {"from": "2026-11-14", "until": null}}))).await;
    assert_eq!(s, 200, "{u}");
    assert_eq!(u["freeze"], json!({"from": "2026-11-14", "until": null}));
    let (s, _) = call(&app, "PATCH", &format!("/api/v1/beans/{id}"), Some(t), Some(json!({"freeze": {"from": "2026-11-14", "until": "2026-11-13"}}))).await;
    assert_eq!(s, 400);
    // Picking a frozen bag for a hub waits until it's thawed (below).
    let (s, u) = call(&app, "PATCH", &format!("/api/v1/beans/{id}"), Some(t), Some(json!({"freeze": {"from": "2026-11-14", "until": "2026-11-16"}}))).await;
    assert_eq!(s, 200, "{u}");
    let (s, r) = call(&app, "POST", &format!("/api/v1/beans/{id}/rebuy"), Some(t), Some(json!({"roast_date": "2026-11-20"}))).await;
    assert_eq!(s, 201);
    assert_eq!(r["roast_date"], "2026-11-20");
    assert_eq!(r["freeze"], Value::Null);
    let (_, a) = call(&app, "POST", &format!("/api/v1/beans/{id}/archive"), Some(t), None).await;
    assert!(a["archived_at"].is_i64());
    let (_, a) = call(&app, "DELETE", &format!("/api/v1/beans/{id}/archive"), Some(t), None).await;
    assert_eq!(a["archived_at"], Value::Null);

    // Photos and the cutout.
    let (s, p1) = multipart(&app, "POST", &format!("/api/v1/beans/{id}/photos"), t, &png(30, 30, 255)).await;
    assert_eq!(s, 201, "{p1}");
    let (_, p2) = multipart(&app, "POST", &format!("/api/v1/beans/{id}/photos"), t, &png(40, 30, 255)).await;
    let (s, list) = call(&app, "PATCH", &format!("/api/v1/beans/{id}/photos"), Some(t), Some(json!({"order": [p2["id"]]}))).await;
    assert_eq!(s, 200, "{list}");
    assert_eq!(list["photos"][0]["id"], p2["id"]);
    let (s, c) = multipart(&app, "PUT", &format!("/api/v1/beans/{id}/cutout"), t, &png(30, 50, 255)).await;
    assert_eq!(s, 200, "{c}");
    assert_eq!(c["warning"], "no_transparency");
    let (_, full) = call(&app, "GET", &format!("/api/v1/beans/{id}"), Some(t), None).await;
    assert!(full["cutout"].is_object());
    // A new bag of it brings the photos (in order) and the cutout along.
    let (s, again) = call(&app, "POST", &format!("/api/v1/beans/{id}/rebuy"), Some(t), Some(json!({"roast_date": null}))).await;
    assert_eq!(s, 201, "{again}");
    assert_eq!(again["roast_date"], Value::Null);
    assert_eq!(again["photos"].as_array().map(Vec::len), Some(2));
    assert_eq!(again["photos"][0]["width"], 40);
    assert!(again["cutout"].is_object());
    assert_ne!(again["cutout"]["id"], full["cutout"]["id"]);
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/beans/{id}/cutout"), Some(t), None).await.0, 204);
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/images/{}", p1["id"].as_str().unwrap()), Some(t), None).await.0, 204);

    // Roasters.
    let (_, rs) = call(&app, "GET", "/api/v1/roasters", Some(t), None).await;
    let rid = rs["roasters"][0]["id"].as_str().unwrap().to_owned();
    let (_, rr) = call(&app, "PATCH", &format!("/api/v1/roasters/{rid}"), Some(t), Some(json!({"url": "https://hill.example"}))).await;
    assert_eq!(rr["url"], "https://hill.example");
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/roasters/{rid}"), Some(t), None).await.0, 409);
    let (s, _) = call(&app, "POST", "/api/v1/roasters", Some(t), Some(json!({"name": "Little Drum"}))).await;
    assert_eq!(s, 201);

    // Hubs: add (token once), rename and move, new token, pick, remove.
    let (s, h) = call(&app, "POST", "/api/v1/hubs", Some(t), Some(json!({"name": "Kitchen", "time_zone": "Europe/Vienna"}))).await;
    assert_eq!(s, 201, "{h}");
    let hid = h["id"].as_str().unwrap().to_owned();
    assert_eq!(h["token"].as_str().unwrap().len(), 40);
    let (_, hu) = call(&app, "PATCH", &format!("/api/v1/hubs/{hid}"), Some(t), Some(json!({"name": "Office", "time_zone": "America/New_York"}))).await;
    assert_eq!(hu["name"], "Office");
    assert_eq!(hu["tz"], "EST5EDT,M3.2.0,M11.1.0");
    let (_, nt) = call(&app, "POST", &format!("/api/v1/hubs/{hid}/token"), Some(t), None).await;
    assert_ne!(nt["token"], h["token"]);
    assert_eq!(call(&app, "PUT", &format!("/api/v1/hubs/{hid}/pick"), Some(t), Some(json!({"bean_id": id}))).await.0, 200);
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/hubs/{hid}/pick"), Some(t), None).await.0, 200);
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/hubs/{hid}"), Some(t), None).await.0, 204);
    let (_, hubs) = call(&app, "GET", "/api/v1/hubs", Some(t), None).await;
    assert_eq!(hubs["hubs"], json!([]));

    // Devices, pairing codes, settings, time zones.
    assert_eq!(call(&app, "POST", "/api/v1/devices", Some(t), Some(json!({"name": "Script", "kind": "agent"}))).await.0, 400, "scripts use API keys");
    let (s, dv) = call(&app, "POST", "/api/v1/devices", Some(t), Some(json!({"name": "Script", "kind": "phone"}))).await;
    assert_eq!(s, 201);
    let (_, list) = call(&app, "GET", "/api/v1/devices", Some(t), None).await;
    assert!(list["devices"].as_array().unwrap().iter().any(|d| d["name"] == "Script"));
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/devices/{}", dv["id"].as_str().unwrap()), Some(t), None).await.0, 204);
    let (s, pc) = call(&app, "POST", "/api/v1/pairing-codes", Some(t), None).await;
    assert_eq!(s, 201);
    assert_eq!(pc["code"].as_str().unwrap().len(), 9);
    let (_, st) = call(&app, "PATCH", "/api/v1/settings", Some(t), Some(json!({"time_zone": "Asia/Tokyo"}))).await;
    assert_eq!(st["time_zone"], "Asia/Tokyo");
    let (_, zs) = call(&app, "GET", "/api/v1/time-zones", Some(t), None).await;
    assert!(zs["time_zones"].as_array().unwrap().len() > 300);

    // Stats, then deleting: a bean without shots goes.
    let (s, stats) = call(&app, "GET", &format!("/api/v1/stats/beans/{id}"), Some(t), None).await;
    assert_eq!(s, 200);
    assert_eq!(stats["summary"]["shots"], 0);
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/beans/{id}"), Some(t), None).await.0, 204);
}

#[tokio::test]
async fn shots_delete_and_restore() {
    let (app, pull) = setup().await;
    let (_, t) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let id = pull_domain::new_id();
    let (s, _) = call(&app, "POST", "/api/v1/shots", Some(&t), Some(json!({"id": id, "source": "phone", "ended": "auto", "duration_ds": 280, "started_at": 1795150000}))).await;
    assert_eq!(s, 201);
    assert_eq!(call(&app, "POST", &format!("/api/v1/shots/{id}/delete"), Some(&t), None).await.0, 204);
    let (_, list) = call(&app, "GET", "/api/v1/shots", Some(&t), None).await;
    assert_eq!(list["shots"], json!([]));
    let (s, back) = call(&app, "POST", &format!("/api/v1/shots/{id}/restore"), Some(&t), None).await;
    assert_eq!(s, 200);
    assert_eq!(back["id"], id.as_str());
}

#[tokio::test]
async fn the_app_signs_in_with_the_password() {
    let (app, pull) = setup().await;
    pull.set_owner("owner", "correct horse").await.unwrap();
    let (s, _) = call(&app, "POST", "/api/v1/login", None, Some(json!({"username": "owner", "password": "wrong one"}))).await;
    assert_eq!(s, 401);
    let (s, b) = call(&app, "POST", "/api/v1/login", None, Some(json!({"username": "owner", "password": "correct horse", "name": "iPhone", "app_version": "0.1.0"}))).await;
    assert_eq!(s, 201, "{b}");
    let token = b["token"].as_str().unwrap();
    let (s, me) = call(&app, "GET", "/api/v1/me", Some(token), None).await;
    assert_eq!(s, 200);
    assert_eq!(me["kind"], "phone");
    assert_eq!(me["name"], "iPhone");
}

#[tokio::test]
async fn a_shot_by_hand() {
    let (_, pull) = setup().await;
    let bean = pull.create_bean(&BeanInput { name: Some("Hartume".into()), ..Default::default() }, None).await.unwrap();
    let at = pull_service::now() - 600;
    let s = pull
        .add_shot_by_hand(pull_service::HandShot { bean_id: Some(bean.row.id.clone()), started_at: at, duration_ds: 285, yield_dg: Some(362), rating: Some(4), note: "Typed in".into(), ..Default::default() })
        .await
        .unwrap();
    assert_eq!((s.started_at, s.duration_ds, s.yield_dg, s.rating, s.source.as_deref(), s.device_id.as_deref()), (Some(at), 285, Some(362), Some(4), None, None));
    assert_eq!(s.bean_name.as_deref(), Some("Hartume"));
    assert!(pull.add_shot_by_hand(pull_service::HandShot { started_at: at, duration_ds: 0, ..Default::default() }).await.is_err());
    assert!(pull.add_shot_by_hand(pull_service::HandShot { started_at: pull_service::now() + 3600, duration_ds: 280, ..Default::default() }).await.is_err());
}

#[tokio::test]
async fn stats_over_every_bag() {
    let (app, pull) = setup().await;
    let bean = pull.create_bean(&BeanInput { name: Some("Hartume".into()), ..Default::default() }, None).await.unwrap();
    for (ago, rating) in [(600, Some(4)), (86_400 * 3, Some(2)), (86_400 * 40, None)] {
        pull.add_shot_by_hand(pull_service::HandShot { bean_id: Some(bean.row.id.clone()), started_at: pull_service::now() - ago, duration_ds: 280, yield_dg: Some(360), dose_dg: Some(180), rating, ..Default::default() })
            .await
            .unwrap();
    }
    let (_, token) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (status, v) = call(&app, "GET", "/api/v1/stats?days=30", Some(&token), None).await;
    assert_eq!(status, 200);
    assert_eq!(v["summary"]["shots"], 2);
    assert_eq!(v["summary"]["rating"], 3.0);
    assert_eq!(v["coffee_g"], 36.0);
    assert_eq!(v["period"], "week");
    assert_eq!(v["beans"][0]["name"], "Hartume");
    assert_eq!(v["hours"].as_array().unwrap().len(), 24);
    let (_, all) = call(&app, "GET", "/api/v1/stats", Some(&token), None).await;
    assert_eq!(all["summary"]["shots"], 3);
}

#[tokio::test]
async fn hub_list_reports_the_saved_machine_assignment() {
    let (app, pull) = setup().await;
    let (_, phone) = pull.create_device(pull_service::DeviceKind::Phone, "iPhone").await.unwrap();
    let (hub, _) = pull.create_hub_in("Kitchen", "Europe/Vienna").await.unwrap();
    let (status, machine) = call(&app, "POST", "/api/v1/machines", Some(&phone), Some(json!({"name": "Micra"}))).await;
    assert_eq!(status, 201, "{machine}");
    let machine_id = machine["id"].as_str().unwrap();
    let path = format!("/api/v1/hubs/{}", hub.id);

    for saved in [Some(machine_id), None] {
        let expected = json!(saved);
        let (status, updated) = call(&app, "PATCH", &path, Some(&phone), Some(json!({"machine_id": saved}))).await;
        assert_eq!(status, 200, "{updated}");
        assert_eq!(updated.get("machine_id"), Some(&expected));

        let (status, list) = call(&app, "GET", "/api/v1/hubs", Some(&phone), None).await;
        assert_eq!(status, 200, "{list}");
        assert_eq!(list["hubs"][0]["id"], hub.id.as_str());
        assert_eq!(list["hubs"][0].get("machine_id"), Some(&expected));
    }
}

#[tokio::test]
async fn app_can_add_a_manual_shot_without_claiming_a_recorded_start() {
    let (app, pull) = setup().await;
    let (device, phone) = pull.create_device(pull_service::DeviceKind::Phone, "iPhone").await.unwrap();
    let (_, other) = pull.create_device(pull_service::DeviceKind::Phone, "iPad").await.unwrap();
    let (_, agent) = pull.store().create_api_key("Assistant", "pull", None).await.unwrap();
    let (_, reader) = pull.store().create_api_key("Shot reader", "shots:read", None).await.unwrap();
    let (_, writer) = pull.store().create_api_key("Shot writer", "shots:write", None).await.unwrap();
    let (_, hub) = pull.create_hub_in("Kitchen", "Europe/Vienna").await.unwrap();
    let id = pull_domain::new_id();
    let path = "/api/v1/shots/manual";
    let draft = json!({
        "id": id, "bean_id": null, "started_at": pull_service::now() - 180,
        "duration_ds": 283, "yield_dg": 364, "dose_dg": 180, "rating": 4,
        "grind": "2.5", "note": "Try finer",
    });
    assert_eq!(call(&app, "POST", path, Some(&agent), Some(draft.clone())).await.0, 403);
    assert_eq!(call(&app, "POST", path, Some(&writer), Some(draft.clone())).await.0, 403);
    assert_eq!(call(&app, "POST", path, Some(&hub), Some(draft.clone())).await.0, 401);
    assert_eq!(call(&app, "POST", path, None, Some(draft.clone())).await.0, 401);
    let mut invalid = draft.clone();
    invalid["duration_ds"] = json!(0);
    assert_eq!(call(&app, "POST", path, Some(&phone), Some(invalid)).await.0, 400);

    let (first, retry) = tokio::join!(
        call(&app, "POST", path, Some(&phone), Some(draft.clone())),
        call(&app, "POST", path, Some(&phone), Some(draft.clone())),
    );
    let mut statuses = [first.0, retry.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 201], "{first:?} {retry:?}");
    assert_eq!(first.1, retry.1);
    assert_eq!(first.1["id"], id);
    assert_eq!(first.1["device"]["id"], device.id);
    assert_eq!(first.1["source"], Value::Null);
    assert_eq!(first.1["ended"], "manual");
    assert_eq!(first.1["note"], "Try finer");
    assert_eq!(call(&app, "POST", path, Some(&other), Some(draft)).await.0, 409);
    assert_eq!(call(&app, "GET", &format!("/api/v1/shots/{id}/curve"), Some(&phone), None).await.0, 404);
    let recorded = |id| json!({"id": id, "source": "phone", "ended": "auto", "duration_ds": 283});
    assert_eq!(call(&app, "POST", "/api/v1/shots", Some(&phone), Some(recorded(id.clone()))).await.0, 409);
    let recorded_id = pull_domain::new_id();
    assert_eq!(call(&app, "POST", "/api/v1/shots", Some(&phone), Some(recorded(recorded_id.clone()))).await.0, 201);
    let minimal = |id| json!({"id": id, "started_at": pull_service::now() - 180, "duration_ds": 283});
    assert_eq!(call(&app, "POST", path, Some(&phone), Some(minimal(recorded_id))).await.0, 409);
    let (status, minimal) = call(&app, "POST", path, Some(&phone), Some(minimal(pull_domain::new_id()))).await;
    assert_eq!(status, 201, "{minimal}");
    assert_eq!(minimal.get("bean"), Some(&Value::Null));
    assert_eq!(minimal["note"], "");
    let detail = format!("/api/v1/shots/{id}");
    assert_eq!(call(&app, "PATCH", &detail, Some(&reader), Some(json!({"yield_dg": 365}))).await.0, 403);
    assert_eq!(call(&app, "PATCH", &detail, Some(&writer), Some(json!({"yield_dg": 0}))).await.0, 400);
    assert_eq!(call(&app, "PATCH", &detail, Some(&writer), Some(json!({"yield_dg": "365"}))).await.0, 400);
    let (status, edited) = call(&app, "PATCH", &detail, Some(&writer), Some(json!({"note": "Still the same yield"}))).await;
    assert_eq!(status, 200);
    assert_eq!(edited["yield_dg"], 364);
    for yield_dg in [json!(365), Value::Null] {
        let (status, shot) = call(&app, "PATCH", &detail, Some(&phone), Some(json!({"yield_dg": yield_dg}))).await;
        assert_eq!(status, 200);
        assert_eq!(shot["yield_dg"], yield_dg);
        assert_eq!(shot["dose_dg"], 180);
    }
}

#[tokio::test]
async fn completed_care_runs_are_idempotent_for_the_originating_device_and_machine() {
    let (app, pull) = setup().await;
    let (_, watch) = pull.create_device(pull_service::DeviceKind::Phone, "Apple Watch").await.unwrap();
    let (_, phone) = pull.create_device(pull_service::DeviceKind::Phone, "iPhone").await.unwrap();
    let (_, agent) = pull.store().create_api_key("Assistant", "pull", None).await.unwrap();
    let mut paths = Vec::new();
    for name in ["Micra", "Other machine"] {
        let (status, machine) = call(&app, "POST", "/api/v1/machines", Some(&watch), Some(json!({"name": name}))).await;
        assert_eq!(status, 201, "{machine}");
        paths.push(format!("/api/v1/machines/{}/care", machine["id"].as_str().unwrap()));
    }

    let id = pull_domain::new_id();
    let at = pull_service::now() - 150;
    let run = json!({"id": id, "kind": "detergent", "at": at, "cycles": 8, "duration_s": 150});
    let path = format!("{}/runs", paths[0]);
    assert_eq!(call(&app, "POST", &path, Some(&agent), Some(run.clone())).await.0, 403);
    let (first, retry) = tokio::join!(
        call(&app, "POST", &path, Some(&watch), Some(run.clone())),
        call(&app, "POST", &path, Some(&watch), Some(run.clone())),
    );
    let mut statuses = [first.0, retry.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 201]);
    assert_eq!(first.1, json!({"id": id}));
    assert_eq!(retry.1, first.1);
    assert_eq!(call(&app, "POST", &path, Some(&phone), Some(run.clone())).await.0, 409);
    assert_eq!(call(&app, "POST", &format!("{}/runs", paths[1]), Some(&watch), Some(run)).await.0, 409);

    let (status, care) = call(&app, "GET", &paths[0], Some(&phone), None).await;
    assert_eq!(status, 200);
    assert_eq!(care["log"], json!([{
        "id": id, "kind": "detergent", "at": at, "source": "app", "device": "Apple Watch",
        "cycles": 8, "duration_s": 150, "note": "",
    }]));
}

#[tokio::test]
async fn hub_care_is_scoped_and_retries_across_both_routes() {
    let (app, pull) = setup().await;
    let (hub, hub_token) = pull.create_hub_in("Kitchen", "Europe/Vienna").await.unwrap();
    let (_, phone) = pull.create_device(pull_service::DeviceKind::Phone, "iPhone").await.unwrap();
    let (_, agent) = pull.store().create_api_key("Care writer", "machine:read machine:write", None).await.unwrap();
    let new_machine = |name| json!({"name": name});
    let (_, kitchen) = call(&app, "POST", "/api/v1/machines", Some(&phone), Some(new_machine("Kitchen Micra"))).await;
    let machine_id = kitchen["id"].as_str().unwrap();
    let care = format!("/api/v1/machines/{machine_id}/care");
    let path = format!("{care}/runs");
    let at = pull_service::now() - 150;
    let run = |id| json!({"id": id, "kind": "backflush", "at": at, "cycles": 5, "duration_s": 50});
    let fallback_id = pull_domain::new_id();

    // Unassigned hubs may address the sole configured machine.
    let mut unset_clock = run(fallback_id.clone());
    unset_clock["at"] = Value::Null;
    let before = pull_service::now();
    let response = call(&app, "POST", &path, Some(&hub_token), Some(unset_clock)).await;
    assert_eq!(response, (201, json!({"id": fallback_id})));
    let (_, other) = call(&app, "POST", "/api/v1/machines", Some(&phone), Some(new_machine("Office Micra"))).await;
    let other_path = format!("/api/v1/machines/{}/care/runs", other["id"].as_str().unwrap());
    assert_eq!(call(&app, "POST", &path, Some(&hub_token), Some(run(pull_domain::new_id()))).await.0, 409);
    pull.set_hub_machine(&hub.id, Some(machine_id)).await.unwrap();
    assert_eq!(call(&app, "POST", &other_path, Some(&hub_token), Some(run(pull_domain::new_id()))).await.0, 403);

    // The hub token is usable only on its legacy API and this controller route.
    assert_eq!(call(&app, "GET", "/api/v1/hubs", Some(&hub_token), None).await.0, 401);
    assert_eq!(call(&app, "GET", &care, Some(&hub_token), None).await.0, 401);
    assert_eq!(call(&app, "POST", &care, Some(&hub_token), Some(json!({"kind": "water_filter"}))).await.0, 401);
    assert_eq!(call(&app, "POST", &path, Some(&agent), Some(run(pull_domain::new_id()))).await.0, 403);
    assert_eq!(call(&app, "POST", &path, None, Some(run(pull_domain::new_id()))).await.0, 401);
    assert_eq!(call(&app, "POST", "/hub/care", Some(&phone), Some(run(pull_domain::new_id()))).await.0, 401);

    // Either concurrent request may win. Both response formats still match
    // their respective contracts, and both refer to the same attributed row.
    let id = pull_domain::new_id();
    let (canonical, legacy) = tokio::join!(
        call(&app, "POST", &path, Some(&hub_token), Some(run(id.clone()))),
        call(&app, "POST", "/hub/care", Some(&hub_token), Some(run(id.clone()))),
    );
    let mut statuses = [canonical.0, legacy.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 201]);
    assert_eq!(canonical.1, json!({"id": id}));
    assert_eq!(legacy.1, json!({"id": id, "created": legacy.0 == 201}));
    assert_eq!(call(&app, "POST", "/hub/care", Some(&hub_token), Some(run(id.clone()))).await, (200, json!({"id": id, "created": false})));
    assert_eq!(call(&app, "POST", &path, Some(&phone), Some(run(id.clone()))).await.0, 409);

    let (_, log) = call(&app, "GET", &care, Some(&phone), None).await;
    let entries = log["log"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    let fallback = entries.iter().find(|row| row["id"] == fallback_id.as_str()).unwrap();
    assert!((before..=pull_service::now()).contains(&fallback["at"].as_i64().unwrap()));
    assert!(entries.contains(&json!({
        "id": id, "kind": "backflush", "at": at, "source": "hub", "device": "Kitchen",
        "cycles": 5, "duration_s": 50, "note": "",
    })));

    // Human entries still accept machine:write and carry a note.
    let (status, manual) = call(&app, "POST", &care, Some(&agent), Some(json!({"kind": "water_filter", "note": "Replaced it"}))).await;
    assert_eq!(status, 201, "{manual}");
    let (_, log) = call(&app, "GET", &care, Some(&phone), None).await;
    let entry = log["log"].as_array().unwrap().iter().find(|row| row["id"] == manual["id"]).unwrap();
    assert_eq!((entry["source"].as_str(), entry["note"].as_str()), (Some("web"), Some("Replaced it")));
}

#[tokio::test]
async fn machines_and_their_token() {
    let (app, pull) = setup().await;
    let (_, phone) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (_, agent) = pull.store().create_api_key("Assistant", "pull", None).await.unwrap();
    let token = "x".repeat(64);

    let (s, e) = call(&app, "POST", "/api/v1/machines", Some(&phone), Some(json!({"name": "Micra", "ble_token": "too short"}))).await;
    assert_eq!(s, 400);
    assert!(!e.to_string().contains("too short"), "{e}");

    let (s, m) = call(&app, "POST", "/api/v1/machines", Some(&phone), Some(json!({"name": "Micra", "model": "Linea Micra", "serial": "MR000000", "ble_token": token}))).await;
    assert_eq!(s, 201, "{m}");
    assert_eq!(m["has_ble_token"], true);
    assert!(m.get("ble_token").is_none());
    let id = m["id"].as_str().unwrap().to_owned();

    let (_, list) = call(&app, "GET", "/api/v1/machines", Some(&phone), None).await;
    assert_eq!(list[0]["name"], "Micra");
    assert!(!list.to_string().contains(&token));

    let (s, t) = call(&app, "GET", &format!("/api/v1/machines/{id}/ble-token"), Some(&phone), None).await;
    assert_eq!((s, t["ble_token"].as_str()), (200, Some(token.as_str())));

    // An API key never gets near it, not even with every scope; the
    // machine list (machine:read) comes without the La Marzocco login.
    let (_, all) = pull.store().create_api_key("Everything", &pull_domain::scopes::all().collect::<Vec<_>>().join(" "), None).await.unwrap();
    for key in [&agent, &all] {
        assert_eq!(call(&app, "GET", &format!("/api/v1/machines/{id}/ble-token"), Some(key), None).await.0, 403);
        for p in [format!("/api/v1/machines/{id}/lm-login")] {
            assert_eq!(call(&app, "PUT", &p, Some(key), Some(json!({"username": "a", "password": "b"}))).await.0, 403, "{p}");
        }
        let (s, list) = call(&app, "GET", "/api/v1/machines", Some(key), None).await;
        assert_eq!(s, 200);
        assert!(list[0].get("lm_username").is_none() && !list.to_string().contains(&token));
    }
    // Without machine:read, not even the list.
    let (_, beans_only) = pull.store().create_api_key("Beans", "beans:read", None).await.unwrap();
    let (s, e) = call(&app, "GET", "/api/v1/machines", Some(&beans_only), None).await;
    assert_eq!(s, 403);
    assert!(e["message"].as_str().unwrap_or("").contains("machine:read"), "{e}");
    assert_eq!(call(&app, "GET", "/api/v1/beans", Some(&beans_only), None).await.0, 200);
    assert_eq!(call(&app, "POST", "/api/v1/beans", Some(&beans_only), Some(json!({"name": "X", "target_g": 36}))).await.0, 403);
    // Expired keys stop.
    let (_, old) = pull.store().create_api_key("Old", "beans:read", Some(pull_service::now() - 1)).await.unwrap();
    assert_eq!(call(&app, "GET", "/api/v1/beans", Some(&old), None).await.0, 401);

    let (s, m) = call(&app, "PATCH", &format!("/api/v1/machines/{id}"), Some(&phone), Some(json!({"ble_token": null}))).await;
    assert_eq!((s, &m["has_ble_token"]), (200, &json!(false)));
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/machines/{id}"), Some(&phone), None).await.0, 204);
    assert_eq!(call(&app, "GET", &format!("/api/v1/machines/{id}/ble-token"), Some(&phone), None).await.0, 404);
}

/// A weight curve as the ShotStopper sends it: `n` of `total` samples.
fn curve(n: i64, total: i64) -> (Value, Value) {
    let s: Vec<[i64; 2]> = (0..n).map(|i| [i * 280 / (n - 1), if i < n / 7 { 0 } else { (i - n / 7) * 3 }]).collect();
    (json!(s), json!(total))
}

/// The watch started the shot and slept; the hub only watched. The hub's
/// curve waits for the watch's record and then rides along with it.
#[tokio::test]
async fn a_hub_run_waits_for_the_owners_record() {
    let (app, pull) = setup().await;
    let (_, hub) = pull.create_hub("kitchen", 3600, "").await.unwrap();
    let (_, watch) = pull.create_device(pull_service::DeviceKind::Phone, "Watch").await.unwrap();
    let (samples, total) = curve(270, 280);
    let run = json!({"run_id": "r-52-7-1", "started_at": 1795150000, "duration_ds": 280, "yield_dg": 361, "ended": "auto", "samples": samples, "samples_total": total});
    let (s, b) = call(&app, "POST", "/hub/runs", Some(&hub), Some(run.clone())).await;
    assert_eq!((s, &b["attached_to"]), (201, &Value::Null), "{b}");
    let run_id = b["id"].as_str().unwrap().to_owned();
    // A repeat is the same run.
    let (s, again) = call(&app, "POST", "/hub/runs", Some(&hub), Some(run)).await;
    assert_eq!((s, &again["id"]), (200, &json!(run_id)));
    // The watch lost FF13 and asks the hub's run.
    let (_, near) = call(&app, "GET", "/api/v1/runs/match?started_at=1795150002", Some(&watch), None).await;
    assert_eq!(near["runs"][0]["duration_ds"], 280);
    // Its record, 3 s off, without a curve: the hub's attaches.
    let id = pull_domain::new_id();
    let (s, _) = call(&app, "POST", "/api/v1/shots", Some(&watch), Some(json!({"id": id, "source": "phone", "ended": "auto", "duration_ds": 280, "started_at": 1795150003}))).await;
    assert_eq!(s, 201);
    let (_, c) = call(&app, "GET", &format!("/api/v1/shots/{id}/curve"), Some(&watch), None).await;
    assert_eq!((&c["from"], &c["samples_received"]), (&json!("hub"), &json!(270)), "{c}");
    // The owner stays the owner: yield, source and device are the watch's.
    let (_, shot) = call(&app, "GET", &format!("/api/v1/shots/{id}"), Some(&watch), None).await;
    assert_eq!(shot["source"], "phone");
    assert!(shot["yield_dg"].is_null());
    // The owner's own curve, more complete, replaces it; a worse one doesn't.
    let (worse, wt) = curve(200, 280);
    let (_, p) = call(&app, "PATCH", &format!("/api/v1/shots/{id}"), Some(&watch), Some(json!({"samples": worse, "samples_total": wt}))).await;
    assert_eq!(p["samples_ignored"], false);
    let (_, c) = call(&app, "GET", &format!("/api/v1/shots/{id}/curve"), Some(&watch), None).await;
    assert_eq!(c["from"], "hub");
    let (better, bt) = curve(279, 280);
    call(&app, "PATCH", &format!("/api/v1/shots/{id}"), Some(&watch), Some(json!({"samples": better, "samples_total": bt}))).await;
    let (_, c) = call(&app, "GET", &format!("/api/v1/shots/{id}/curve"), Some(&watch), None).await;
    assert_eq!((&c["from"], &c["samples_received"]), (&json!("owner"), &json!(279)));
    // Attached runs aren't offered again.
    let (_, near) = call(&app, "GET", "/api/v1/runs/match?started_at=1795150002", Some(&watch), None).await;
    assert_eq!(near["runs"], json!([]));
}

/// The record first, the run later; a run that fits two shots waits; a bad
/// curve is ignored, never a 400.
#[tokio::test]
async fn a_late_run_attaches_and_ambiguity_waits() {
    let (app, pull) = setup().await;
    let (_, hub) = pull.create_hub("kitchen", 3600, "").await.unwrap();
    let (_, ipad) = pull.create_device(pull_service::DeviceKind::Phone, "iPad").await.unwrap();
    let (_, phone) = pull.create_device(pull_service::DeviceKind::Phone, "iPhone").await.unwrap();
    let a = pull_domain::new_id();
    call(&app, "POST", "/api/v1/shots", Some(&ipad), Some(json!({"id": a, "source": "phone", "ended": "auto", "duration_ds": 300, "started_at": 1795160000}))).await;
    let (samples, total) = curve(280, 290);
    let (_, b) = call(&app, "POST", "/hub/runs", Some(&hub), Some(json!({"run_id": "r-1", "started_at": 1795160001, "duration_ds": 300, "samples": samples, "samples_total": total}))).await;
    assert_eq!(b["attached_to"], json!(a));
    // Two shots of the same length at the same time: nothing attaches.
    for t in [&ipad, &phone] {
        call(&app, "POST", "/api/v1/shots", Some(t), Some(json!({"id": pull_domain::new_id(), "source": "phone", "ended": "manual", "duration_ds": 250, "started_at": 1795170000}))).await;
    }
    let (_, b) = call(&app, "POST", "/hub/runs", Some(&hub), Some(json!({"run_id": "r-2", "started_at": 1795170000, "duration_ds": 250, "samples": samples, "samples_total": total}))).await;
    assert_eq!(b["attached_to"], Value::Null);
    // A bad curve: 200, ignored, nothing kept.
    let (s, b) = call(&app, "POST", "/hub/runs", Some(&hub), Some(json!({"run_id": "r-3", "duration_ds": 250, "samples": [[0, 0]], "samples_total": 1}))).await;
    assert_eq!((s, &b["samples_ignored"]), (200, &json!(true)), "{b}");
    assert_eq!(call(&app, "POST", "/hub/runs", Some(&hub), Some(json!({"duration_ds": 250}))).await.0, 400);
    // Only hubs post runs.
    assert_eq!(call(&app, "POST", "/hub/runs", Some(&phone), Some(json!({"run_id": "x", "duration_ds": 1}))).await.0, 401);
}

#[tokio::test]
async fn a_device_says_what_it_is() {
    let (app, pull) = setup().await;
    let (code, _) = pull.new_pairing_code().await.unwrap();
    assert_eq!(call(&app, "POST", "/api/v1/pair", None, Some(json!({"code": code, "platform": "toaster"}))).await.0, 400);
    let (s, b) = call(&app, "POST", "/api/v1/pair", None, Some(json!({"code": code, "name": "Wrist", "platform": "watch"}))).await;
    assert_eq!((s, &b["platform"]), (201, &json!("watch")));
    let (_, list) = call(&app, "GET", "/api/v1/devices", Some(b["token"].as_str().unwrap()), None).await;
    assert!(list["devices"].as_array().unwrap().iter().any(|d| d["name"] == "Wrist" && d["platform"] == "watch"), "{list}");
    // A shot carries its device's platform; a hub's is null.
    let token = b["token"].as_str().unwrap();
    let id = pull_domain::new_id();
    call(&app, "POST", "/api/v1/shots", Some(token), Some(json!({"id": id, "source": "phone", "ended": "auto", "duration_ds": 280, "started_at": 1795150000}))).await;
    let (_, shot) = call(&app, "GET", &format!("/api/v1/shots/{id}"), Some(token), None).await;
    assert_eq!(shot["device"]["platform"], "watch", "{shot}");
    let (_, list) = call(&app, "GET", "/api/v1/shots", Some(token), None).await;
    assert_eq!(list["shots"][0]["device"]["platform"], "watch");
    let (_, hub) = pull.create_hub("kitchen", 3600, "").await.unwrap();
    let hub_shot = pull_domain::new_id();
    let (s, _) = call(&app, "POST", "/hub/shots", Some(&hub), Some(json!({"id": hub_shot, "source": "hub", "ended": "auto", "duration_ds": 270, "yield_dg": 360}))).await;
    assert!(s == 200 || s == 201, "{s}");
    let (_, shot) = call(&app, "GET", &format!("/api/v1/shots/{hub_shot}"), Some(token), None).await;
    assert_eq!((&shot["device"]["kind"], &shot["device"]["platform"]), (&json!("hub"), &Value::Null), "{shot}");
}

/// The boiler is edited as one: both parts replaced, null clears, a bad
/// value is a 400 (not dropped as from a hub), and the feed says so.
#[tokio::test]
async fn the_boiler_can_be_edited() {
    let (app, pull) = setup().await;
    let (_, phone) = pull.create_device(pull_service::DeviceKind::Phone, "iPhone").await.unwrap();
    let id = pull_domain::new_id();
    call(&app, "POST", "/api/v1/shots", Some(&phone), Some(json!({"id": id, "source": "phone", "ended": "auto", "duration_ds": 280, "started_at": 1795150000}))).await;
    let path = format!("/api/v1/shots/{id}");
    let (_, feed) = call(&app, "GET", "/api/v1/changes?since=0", Some(&phone), None).await;
    let seq = feed["next"].as_i64().or_else(|| feed["seq"].as_i64()).unwrap_or(0);
    let (s, b) = call(&app, "PATCH", &path, Some(&phone), Some(json!({"boiler": {"current": 92.46, "target": 93}}))).await;
    assert_eq!((s, &b["boiler"]), (200, &json!({"current": 92.5, "target": 93.0})), "{b}");
    let (_, feed) = call(&app, "GET", &format!("/api/v1/changes?since={seq}"), Some(&phone), None).await;
    assert!(feed["changes"].as_array().unwrap().iter().any(|c| c["entity"] == "brew" && c["id"] == json!(id)), "{feed}");
    // A part left out is cleared.
    let (_, b) = call(&app, "PATCH", &path, Some(&phone), Some(json!({"boiler": {"target": 94.0}}))).await;
    assert_eq!(b["boiler"], json!({"current": null, "target": 94.0}));
    // Other edits leave it.
    let (_, b) = call(&app, "PATCH", &path, Some(&phone), Some(json!({"note": "ok"}))).await;
    assert_eq!(b["boiler"], json!({"current": null, "target": 94.0}));
    for bad in [json!({"current": 151}), json!({"current": -0.5}), json!({"target": "93"}), json!(93)] {
        let (s, b) = call(&app, "PATCH", &path, Some(&phone), Some(json!({"boiler": bad}))).await;
        assert_eq!(s, 400, "{bad}: {b}");
    }
    let (_, b) = call(&app, "PATCH", &path, Some(&phone), Some(json!({"boiler": null}))).await;
    assert_eq!(b["boiler"], Value::Null);
    // Typed into the app.
    let manual = |boiler: Value| json!({"id": pull_domain::new_id(), "started_at": pull_service::now() - 60, "duration_ds": 280, "boiler": boiler});
    let (s, b) = call(&app, "POST", "/api/v1/shots/manual", Some(&phone), Some(manual(json!({"current": 92.0, "target": 93.0})))).await;
    assert_eq!((s, &b["boiler"]), (201, &json!({"current": 92.0, "target": 93.0})), "{b}");
    assert_eq!(call(&app, "POST", "/api/v1/shots/manual", Some(&phone), Some(manual(json!({"current": 300})))).await.0, 400);
}

/// A hub's boiler reading on a run it only watched lands on the app's
/// shot when that has none, and never overwrites one.
#[tokio::test]
async fn a_run_brings_its_boiler() {
    let (app, pull) = setup().await;
    let (_, hub) = pull.create_hub("kitchen", 3600, "").await.unwrap();
    let (_, watch) = pull.create_device(pull_service::DeviceKind::Phone, "Watch").await.unwrap();
    let (samples, total) = curve(270, 280);
    let (a, b) = (pull_domain::new_id(), pull_domain::new_id());
    call(&app, "POST", "/api/v1/shots", Some(&watch), Some(json!({"id": a, "source": "phone", "ended": "auto", "duration_ds": 280, "started_at": 1795150000}))).await;
    call(&app, "POST", "/api/v1/shots", Some(&watch), Some(json!({"id": b, "source": "phone", "ended": "auto", "duration_ds": 300, "started_at": 1795160000, "boiler": {"current": 90.0, "target": 91.0}}))).await;
    let (_, r) = call(&app, "POST", "/hub/runs", Some(&hub), Some(json!({"run_id": "r-a", "started_at": 1795150001, "duration_ds": 280, "samples": samples, "samples_total": total, "boiler": {"current": 92.5, "target": 93.0}}))).await;
    assert_eq!(r["attached_to"], json!(a));
    let (_, r) = call(&app, "POST", "/hub/runs", Some(&hub), Some(json!({"run_id": "r-b", "started_at": 1795160001, "duration_ds": 300, "samples": samples, "samples_total": total, "boiler": {"current": 92.5, "target": 93.0}}))).await;
    assert_eq!(r["attached_to"], json!(b));
    let (_, s) = call(&app, "GET", &format!("/api/v1/shots/{a}"), Some(&watch), None).await;
    assert_eq!(s["boiler"], json!({"current": 92.5, "target": 93.0}));
    let (_, s) = call(&app, "GET", &format!("/api/v1/shots/{b}"), Some(&watch), None).await;
    assert_eq!(s["boiler"], json!({"current": 90.0, "target": 91.0}));
    // An odd reading is dropped, never the run.
    let (s, r) = call(&app, "POST", "/hub/runs", Some(&hub), Some(json!({"run_id": "r-c", "started_at": 1795170000, "duration_ds": 250, "samples": samples, "samples_total": total, "boiler": {"current": "hot"}}))).await;
    assert_eq!((s, r["id"].is_string()), (201, true), "{r}");
}

/// "Get logs" from a script: `logs:request` sets the hub's request, a
/// second call keeps the one open request, `logs:read` alone can't.
#[tokio::test]
async fn a_key_can_ask_a_hub_for_its_log() {
    let (app, pull) = setup().await;
    let (hub, _) = pull.create_hub("kitchen", 3600, "").await.unwrap();
    let (_, asker) = pull.store().create_api_key("Logs", "hubs:read logs:request", None).await.unwrap();
    let (_, reader) = pull.store().create_api_key("Reader", "logs:read", None).await.unwrap();
    let path = format!("/api/v1/hubs/{}/logs-request", hub.id);

    // The hub list gives the id a script needs, and no open request yet.
    let (s, list) = call(&app, "GET", "/api/v1/hubs", Some(&asker), None).await;
    assert_eq!(s, 200);
    assert_eq!((list["hubs"][0]["id"].as_str(), &list["hubs"][0]["logs_wanted"]), (Some(hub.id.as_str()), &Value::Null));

    let (s, e) = call(&app, "POST", &path, Some(&reader), None).await;
    assert_eq!(s, 403);
    assert!(e["message"].as_str().unwrap_or("").contains("logs:request"), "{e}");

    let (s, r) = call(&app, "POST", &path, Some(&asker), None).await;
    assert_eq!(s, 202, "{r}");
    assert_eq!((r["hub_id"].as_str(), &r["already_open"]), (Some(hub.id.as_str()), &json!(false)));
    let at = r["requested_at"].as_i64().unwrap();
    assert_eq!(pull.store().hub(&hub.id).await.unwrap().logs_wanted, Some(at));

    let (s, again) = call(&app, "POST", &path, Some(&asker), None).await;
    assert_eq!((s, &again["requested_at"], &again["already_open"]), (202, &json!(at), &json!(true)));
    let (_, list) = call(&app, "GET", "/api/v1/hubs", Some(&asker), None).await;
    assert_eq!(list["hubs"][0]["logs_wanted"], json!(at));

    assert_eq!(call(&app, "POST", "/api/v1/hubs/nope/logs-request", Some(&asker), None).await.0, 404);
}

/// `last_shot_ds` on every bean, as in `/hub/state`: the latest shot's
/// duration, deleted ones skipped; a rebuy starts without one.
#[tokio::test]
async fn beans_carry_their_last_shot_duration() {
    let (app, pull) = setup().await;
    let (_, t) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let t = t.as_str();
    let (s, b) = call(&app, "POST", "/api/v1/beans", Some(t), Some(json!({"name": "Kigeyo"}))).await;
    assert_eq!(s, 201, "{b}");
    assert_eq!(b["last_shot_ds"], Value::Null);
    let id = b["id"].as_str().unwrap().to_owned();
    let get = || async { call(&app, "GET", &format!("/api/v1/beans/{id}"), Some(t), None).await.1["last_shot_ds"].clone() };
    let listed = || async {
        let (_, l) = call(&app, "GET", "/api/v1/beans", Some(t), None).await;
        l["beans"].as_array().unwrap().iter().find(|b| b["id"] == id.as_str()).unwrap()["last_shot_ds"].clone()
    };
    assert_eq!(get().await, Value::Null);

    let (first, second) = (pull_domain::new_id(), pull_domain::new_id());
    for (sid, ds, at) in [(&first, 280, 1795150000), (&second, 312, 1795153600)] {
        let (s, r) = call(&app, "POST", "/api/v1/shots", Some(t), Some(json!({"id": sid, "bean_id": id, "source": "phone", "ended": "auto", "duration_ds": ds, "started_at": at}))).await;
        assert_eq!(s, 201, "{r}");
    }
    assert_eq!(get().await, 312);
    assert_eq!(listed().await, 312);
    let (_, p) = call(&app, "PATCH", &format!("/api/v1/beans/{id}"), Some(t), Some(json!({"target_g": 38}))).await;
    assert_eq!(p["last_shot_ds"], 312);

    assert_eq!(call(&app, "POST", &format!("/api/v1/shots/{second}/delete"), Some(t), None).await.0, 204);
    assert_eq!(get().await, 280);
    assert_eq!(listed().await, 280);

    let (s, r) = call(&app, "POST", &format!("/api/v1/beans/{id}/rebuy"), Some(t), Some(json!({"roast_date": null}))).await;
    assert_eq!(s, 201, "{r}");
    assert_eq!(r["last_shot_ds"], Value::Null);
}

#[tokio::test]
async fn beans_carry_a_flavour_profile() {
    let (app, pull) = setup().await;
    let (_, t) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let t = t.as_str();
    let (s, b) = call(&app, "POST", "/api/v1/beans", Some(t), Some(json!({"name": "Zarza Bloom"}))).await;
    assert_eq!(s, 201, "{b}");
    assert_eq!(b["aromatics"], json!([]));
    let id = b["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/beans/{id}");
    // A list, trimmed, repeats dropped.
    let (s, p) = call(&app, "PATCH", &path, Some(t), Some(json!({"aromatics": [" Raspberry ", "Blueberry", "raspberry", "Juicy  & Sweet"]}))).await;
    assert_eq!(s, 200, "{p}");
    assert_eq!(p["aromatics"], json!(["Raspberry", "Blueberry", "Juicy & Sweet"]));
    // Other fields leave it alone.
    let (_, p) = call(&app, "PATCH", &path, Some(t), Some(json!({"target_g": 38}))).await;
    assert_eq!(p["aromatics"], json!(["Raspberry", "Blueberry", "Juicy & Sweet"]));
    // One string with commas works too, and a rebuy copies it.
    let (_, p) = call(&app, "PATCH", &path, Some(t), Some(json!({"aromatics": "Almond, Chocolate,Cherry"}))).await;
    assert_eq!(p["aromatics"], json!(["Almond", "Chocolate", "Cherry"]));
    let (_, r) = call(&app, "POST", &format!("{path}/rebuy"), Some(t), Some(json!({"roast_date": null}))).await;
    assert_eq!(r["aromatics"], json!(["Almond", "Chocolate", "Cherry"]));
    // Too long, too many, wrong type.
    assert_eq!(call(&app, "PATCH", &path, Some(t), Some(json!({"aromatics": ["x".repeat(41)]}))).await.0, 400);
    assert_eq!(call(&app, "PATCH", &path, Some(t), Some(json!({"aromatics": (0..13).map(|i| format!("n{i}")).collect::<Vec<_>>()}))).await.0, 400);
    assert_eq!(call(&app, "PATCH", &path, Some(t), Some(json!({"aromatics": [1]}))).await.0, 400);
    // null clears.
    let (_, p) = call(&app, "PATCH", &path, Some(t), Some(json!({"aromatics": null}))).await;
    assert_eq!(p["aromatics"], json!([]));
}

#[tokio::test]
async fn beans_carry_origin_details_rating_and_price() {
    let (app, pull) = setup().await;
    let (_, t) = pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let t = t.as_str();
    let (s, b) = call(&app, "POST", "/api/v1/beans", Some(t), Some(json!({"name": "Cookie Crumble", "country": "Colombia", "processing": "Advanced Washed", "farmer": "Example Producer", "variety": "Castillo", "roasting_type": "omni", "price": 19.9, "cup_score": 86.5}))).await;
    assert_eq!(s, 201, "{b}");
    // No line of its own: country and process.
    assert_eq!(b["origin"], "Colombia, Advanced Washed");
    assert_eq!(b["origin_own"], "");
    assert_eq!(b["price"], 19.9);
    assert_eq!(b["cup_score"], 86.5);
    assert_eq!(b["roasting_type"], "omni");
    assert_eq!(b["decaffeinated"], false);
    assert_eq!(b["rating"], Value::Null);
    let id = b["id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/beans/{id}");
    let (_, p) = call(&app, "PATCH", &path, Some(t), Some(json!({"origin": "Colombia, spice", "rating": 4, "decaffeinated": true}))).await;
    assert_eq!(p["origin"], "Colombia, spice");
    assert_eq!(p["origin_own"], "Colombia, spice");
    assert_eq!(p["rating"], 4);
    assert_eq!(p["decaffeinated"], true);
    // A rebuy copies the details, not the rating.
    let (_, r) = call(&app, "POST", &format!("{path}/rebuy"), Some(t), Some(json!({"roast_date": null}))).await;
    assert_eq!(r["variety"], "Castillo");
    assert_eq!(r["price"], 19.9);
    assert_eq!(r["rating"], Value::Null);
    // Clearing and limits.
    let (_, p) = call(&app, "PATCH", &path, Some(t), Some(json!({"origin": "", "rating": null, "price": null, "roasting_type": null}))).await;
    assert_eq!(p["origin"], "Colombia, Advanced Washed");
    assert_eq!(p["rating"], Value::Null);
    assert_eq!(p["price"], Value::Null);
    assert_eq!(p["roasting_type"], Value::Null);
    assert_eq!(call(&app, "PATCH", &path, Some(t), Some(json!({"rating": 6}))).await.0, 400);
    assert_eq!(call(&app, "PATCH", &path, Some(t), Some(json!({"roasting_type": "turkish"}))).await.0, 400);
    assert_eq!(call(&app, "PATCH", &path, Some(t), Some(json!({"cup_score": 101}))).await.0, 400);
    assert_eq!(call(&app, "PATCH", &path, Some(t), Some(json!({"elevation": "x".repeat(41)}))).await.0, 400);
}
