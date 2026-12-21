//! Kettles: plain and smart ones, the kettle on filter brews (carried over,
//! default, backfill), and a smart kettle driven through a stand-in for the
//! Stagg EKG Pro's command page (whole °F writes, dial steps only while on).

use std::sync::{Arc, Mutex};

use axum::{Router, body::Body, extract::Query, http::Request, routing::get};
use http_body_util::BodyExt;
use pull_service::{DeviceKind, Pull};
use pull_store::Store;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn setup() -> (Router, Pull, String) {
    let store = Store::memory().await.unwrap();
    let pull = Pull::new(store, pull_media::Files::new(std::env::temp_dir().join(format!("pull-kettle-test-{}", pull_domain::new_id()))));
    let (_, token) = pull.create_device(DeviceKind::Phone, "Phone").await.unwrap();
    (pull_http::router(pull.clone()), pull, token)
}

async fn call(app: &Router, method: &str, path: &str, token: &str, body: Option<Value>) -> (u16, Value) {
    let r = Request::builder().method(method).uri(path).header("Authorization", format!("Bearer {token}"));
    let req = match body {
        Some(b) => r.header("Content-Type", "application/json").body(Body::from(b.to_string())).unwrap(),
        None => r.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// The kettle as the stand-in keeps it: mode, water, target in half °C.
struct Fake {
    mode: &'static str,
    water: f64,
    target: f64,
    hold: i64,
    chime: i64,
    log: Vec<String>,
}

async fn fake_kettle() -> (String, Arc<Mutex<Fake>>) {
    let k = Arc::new(Mutex::new(Fake { mode: "S_Off", water: 40.0, target: 93.0, hold: 30, chime: 10, log: Vec::new() }));
    let state = k.clone();
    let app = Router::new().route(
        "/cli",
        get(move |Query(q): Query<std::collections::HashMap<String, String>>| {
            let state = state.clone();
            async move {
                let cmd = q.get("cmd").cloned().unwrap_or_default();
                let mut k = state.lock().unwrap();
                k.log.push(cmd.clone());
                let words: Vec<&str> = cmd.split(' ').collect();
                let mut out = String::new();
                match words.as_slice() {
                    ["state"] => {
                        out = format!("mode={}\ntempr={:.6} C\ntemprB=99.0 C\ntemprT={:.6} C\n", k.mode, k.water, k.target);
                    }
                    ["prts"] => out = format!("st: clockmode=0\nst: altitude=240 m\nst: hold={}\nst: chime={}\nst: units=1\nst: boil=0\n", k.hold, k.chime),
                    // Whole °F, stored as °F: the target lands off the half degree.
                    ["setsetting", "settempr", f] => {
                        k.target = (f.parse::<f64>().unwrap() - 32.0) / 1.8;
                    }
                    ["setsetting", "hold", v] => k.hold = v.parse().unwrap(),
                    ["setsetting", "chime", v] => k.chime = v.parse().unwrap(),
                    ["setstate", "S_Heat"] => k.mode = "S_Heat",
                    ["setstate", "S_Off"] => k.mode = "S_Off",
                    // A step snaps onto the half-degree grid, then moves along it.
                    ["w"] if k.mode != "S_Off" => k.target = if (k.target * 2.0).fract() == 0.0 { k.target + 0.5 } else { (k.target * 2.0).ceil() / 2.0 },
                    ["q"] if k.mode != "S_Off" => k.target = if (k.target * 2.0).fract() == 0.0 { k.target - 0.5 } else { (k.target * 2.0).floor() / 2.0 },
                    ["w"] | ["q"] => {}
                    _ => return format!("unknown command '{cmd}'"),
                }
                format!("<form></form>\nI (1) Cli: cmd len 5: '{cmd}'\n{out}I (2) Cli: command '{}' ret 0\n", words[0])
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (addr.to_string(), k)
}

#[tokio::test]
async fn kettles_on_filter_brews() {
    let (app, pull, t) = setup().await;
    let t = t.as_str();
    let (_, w) = call(&app, "POST", "/api/v1/brewers", t, Some(json!({"name": "Origami", "method": "pourover"}))).await;
    // A brew before any kettle: none, and the backfill later picks it up.
    let early = pull_domain::new_id();
    let (s, b) = call(&app, "POST", "/api/v1/brews", t, Some(json!({"id": early, "brewer_id": w["id"], "duration_ds": 1800}))).await;
    assert_eq!((s, b["kettle"].clone()), (201, Value::Null));

    // The first kettle is the default; a smart one needs an address.
    let (s, _) = call(&app, "POST", "/api/v1/kettles", t, Some(json!({"name": "Stagg", "kind": "stagg_ekg_pro"}))).await;
    assert_eq!(s, 400);
    let (s, stagg) = call(&app, "POST", "/api/v1/kettles", t, Some(json!({"name": "Stagg", "kind": "stagg_ekg_pro", "address": "fellow-ekg-pro.lan"}))).await;
    assert_eq!((s, stagg["default"].clone(), stagg["smart"].clone(), stagg["kind_label"].clone()), (201, json!(true), json!(true), json!("Fellow Stagg EKG Pro")));
    let (_, plain) = call(&app, "POST", "/api/v1/kettles", t, Some(json!({"name": "Stovetop", "address": "ignored.lan"}))).await;
    assert_eq!((plain["default"].clone(), plain["smart"].clone(), plain["address"].clone()), (json!(false), json!(false), json!("")));
    let (s, _) = call(&app, "POST", "/api/v1/kettles", t, Some(json!({"name": "x", "kind": "stagg_ekg_pro", "address": "http://a/b?c"}))).await;
    assert_eq!(s, 400);

    // Backfill: the earlier brew gets the Stagg.
    assert_eq!(pull.backfill_kettle(stagg["id"].as_str().unwrap()).await.unwrap(), 1);
    let (_, b) = call(&app, "GET", &format!("/api/v1/brews/{early}"), t, None).await;
    assert_eq!(b["kettle"]["name"], "Stagg");

    // New brews take the last brew's kettle; one sent wins; null is none.
    let (_, d) = call(&app, "GET", "/api/v1/brews/defaults", t, None).await;
    assert_eq!(d["kettle_id"], stagg["id"]);
    let id2 = pull_domain::new_id();
    let (_, b2) = call(&app, "POST", "/api/v1/brews", t, Some(json!({"id": id2, "brewer_id": w["id"], "duration_ds": 1700, "kettle_id": plain["id"]}))).await;
    assert_eq!(b2["kettle"]["name"], "Stovetop");
    let (_, d) = call(&app, "GET", "/api/v1/brews/defaults", t, None).await;
    assert_eq!(d["kettle_id"], plain["id"]);
    let (_, b3) = call(&app, "PATCH", &format!("/api/v1/brews/{id2}"), t, Some(json!({"kettle_id": null}))).await;
    assert_eq!(b3["kettle"], Value::Null);

    // Shots never take a kettle.
    let (s, shot) = call(&app, "POST", "/api/v1/shots", t, Some(json!({"id": pull_domain::new_id(), "source": "phone", "ended": "auto", "duration_ds": 290}))).await;
    assert_eq!(s, 201, "{shot}");
    let (_, sb) = call(&app, "GET", &format!("/api/v1/brews/{}", shot["id"].as_str().unwrap()), t, None).await;
    assert_eq!(sb["kettle"], Value::Null);

    // A kettle with brews is archived, not deleted; the default moves.
    let (s, _) = call(&app, "DELETE", &format!("/api/v1/kettles/{}", stagg["id"].as_str().unwrap()), t, None).await;
    assert_eq!(s, 409);
    let (_, k) = call(&app, "PATCH", &format!("/api/v1/kettles/{}", plain["id"].as_str().unwrap()), t, Some(json!({"default": true}))).await;
    assert_eq!(k["default"], true);
    let (_, list) = call(&app, "GET", "/api/v1/kettles", t, None).await;
    assert_eq!(list["kettles"].as_array().unwrap().iter().filter(|k| k["default"] == true).count(), 1);

    // The changes feed carries kettles for the app's cache.
    let (_, ch) = call(&app, "GET", "/api/v1/changes?since=0&include=1", t, None).await;
    assert!(ch["changes"].as_array().unwrap().iter().any(|c| c["entity"] == "kettle" && c["data"]["name"] == "Stovetop"), "{ch}");

    // A plain kettle has no live status.
    let (s, _) = call(&app, "GET", &format!("/api/v1/kettles/{}/status", plain["id"].as_str().unwrap()), t, None).await;
    assert_eq!(s, 400);
}

#[tokio::test]
async fn a_smart_kettle_through_its_command_page() {
    let (app, _pull, t) = setup().await;
    let t = t.as_str();
    let (addr, fake) = fake_kettle().await;
    let (_, k) = call(&app, "POST", "/api/v1/kettles", t, Some(json!({"name": "Stagg", "kind": "stagg_ekg_pro", "address": addr}))).await;
    let id = k["id"].as_str().unwrap().to_owned();

    let (s, st) = call(&app, "GET", &format!("/api/v1/kettles/{id}/status"), t, None).await;
    assert_eq!((s, st["state"].clone(), st["target_c"].clone(), st["temp_c"].clone()), (200, json!("off"), json!(93.0), json!(40.0)));

    // Off: the target goes in as whole °F and waits for the half degree.
    let (s, st) = call(&app, "PUT", &format!("/api/v1/kettles/{id}/target"), t, Some(json!({"target_c": 92.5}))).await;
    assert_eq!(s, 200, "{st}");
    assert_eq!(st["pending_target_c"], 92.5);
    assert!(fake.lock().unwrap().log.contains(&"setsetting settempr 199".to_owned()));
    assert!(!fake.lock().unwrap().log.iter().any(|c| c == "w" || c == "q"), "no dial steps while off");

    // Heat (a tap): once it heats the dial puts the target on 92.5, one step at a time.
    let (s, st) = call(&app, "POST", &format!("/api/v1/kettles/{id}/heat"), t, None).await;
    assert_eq!((s, st["state"].clone()), (200, json!("heating")));
    assert_eq!((st["target_c"].clone(), st["pending_target_c"].clone()), (json!(92.5), Value::Null), "{st}");
    assert_eq!(fake.lock().unwrap().target, 92.5);

    // Ready and lifted come from the kettle's own mode.
    fake.lock().unwrap().mode = "S_Hold";
    tokio::time::sleep(std::time::Duration::from_millis(1600)).await;
    let (_, st) = call(&app, "GET", &format!("/api/v1/kettles/{id}/status"), t, None).await;
    assert_eq!(st["state"], "ready");

    // Settings: read, then only the changed ones written.
    let (_, set) = call(&app, "GET", &format!("/api/v1/kettles/{id}/settings"), t, None).await;
    assert_eq!((set["hold_min"].clone(), set["chime"].clone()), (json!(30), json!(10)));
    let (s, set) = call(&app, "PUT", &format!("/api/v1/kettles/{id}/settings"), t, Some(json!({"chime": 3}))).await;
    assert_eq!((s, set["chime"].clone()), (200, json!(3)));
    let (s, _) = call(&app, "PUT", &format!("/api/v1/kettles/{id}/settings"), t, Some(json!({"chime": 11}))).await;
    assert_eq!(s, 400);
    let (s, _) = call(&app, "PUT", &format!("/api/v1/kettles/{id}/target"), t, Some(json!({"target_c": 30}))).await;
    assert_eq!(s, 400);

    let (_, st) = call(&app, "POST", &format!("/api/v1/kettles/{id}/off"), t, None).await;
    assert_eq!(st["state"], "off");
    // Nothing but the allowed commands went to the kettle.
    let allowed = |c: &str| c == "state" || c == "prts" || c == "w" || c == "q" || c.starts_with("setsetting ") || c.starts_with("setstate S_");
    assert!(fake.lock().unwrap().log.iter().all(|c| allowed(c)), "{:?}", fake.lock().unwrap().log);
}

#[tokio::test]
async fn an_unreachable_kettle_is_offline_not_an_error() {
    let (app, _pull, t) = setup().await;
    let (_, k) = call(&app, "POST", "/api/v1/kettles", &t, Some(json!({"name": "Gone", "kind": "stagg_ekg_pro", "address": "127.0.0.1:9"}))).await;
    let (s, st) = call(&app, "GET", &format!("/api/v1/kettles/{}/status", k["id"].as_str().unwrap()), &t, None).await;
    assert_eq!((s, st["state"].clone()), (200, json!("offline")));
    assert!(st["error"].is_string());
}
