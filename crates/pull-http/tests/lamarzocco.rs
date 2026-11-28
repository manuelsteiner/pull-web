//! Pre-brewing through La Marzocco's cloud, against a stand-in for it that
//! checks the installation's proof and every request's signature the way
//! pylamarzocco 2.6 produces them.

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use http_body_util::BodyExt;
use pull_service::{DeviceKind, Pull, lamarzocco::request_proof};
use pull_store::Store;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

const SERIAL: &str = "MR000123";

#[derive(Default)]
struct Lm {
    /// installation id → public key DER
    keys: Vec<(String, Vec<u8>)>,
    password: String,
    policy: bool,
    connected: bool,
    mode: String,
    prebrew: (f64, f64),
    preinfusion: (f64, f64),
    commands: Vec<(String, Value)>,
    bad_signatures: usize,
    /// A Micra not plumbed in: no pre-infusion (as the real one reports).
    no_preinfusion: bool,
    power: String,
    coffee: f64,
    steam: bool,
    level: String,
    standby: (bool, i64, String),
}

type Mock = Arc<Mutex<Lm>>;

fn secret(id: &str, pk: &[u8]) -> [u8; 32] {
    let triple = format!("{id}.{}.{}", B64.encode(pk), B64.encode(Sha256::digest(id.as_bytes())));
    Sha256::digest(triple.as_bytes()).into()
}

/// The checks La Marzocco makes on a signed request.
fn signed(lm: &mut Lm, h: &HeaderMap) -> bool {
    let get = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_owned();
    let id = get("X-App-Installation-Id");
    let Some((_, pk)) = lm.keys.iter().find(|(i, _)| *i == id) else {
        lm.bad_signatures += 1;
        return false;
    };
    let input = format!("{id}.{}.{}", get("X-Nonce"), get("X-Timestamp"));
    let data = format!("{input}.{}", request_proof(&input, &secret(&id, pk)));
    let key = openssl::pkey::PKey::public_key_from_der(pk).unwrap();
    let mut v = openssl::sign::Verifier::new(openssl::hash::MessageDigest::sha256(), &key).unwrap();
    v.update(data.as_bytes()).unwrap();
    let ok = B64.decode(get("X-Request-Signature")).ok().is_some_and(|s| v.verify(&s).unwrap_or(false));
    if !ok {
        lm.bad_signatures += 1;
    }
    ok
}

/// `Some(answer)` when the request must be refused.
fn refused(lm: &mut Lm, h: &HeaderMap) -> Option<Response> {
    if !signed(lm, h) || h.get("Authorization").and_then(|v| v.to_str().ok()) != Some("Bearer access-1") {
        return Some(StatusCode::UNAUTHORIZED.into_response());
    }
    if lm.policy {
        return Some((StatusCode::FORBIDDEN, Json(json!({"code": "USER_MUST_ACCEPT_POLICY"}))).into_response());
    }
    None
}

async fn init(State(m): State<Mock>, h: HeaderMap, Json(b): Json<Value>) -> StatusCode {
    let id = h.get("X-App-Installation-Id").unwrap().to_str().unwrap().to_owned();
    let pk = B64.decode(b["pk"].as_str().unwrap()).unwrap();
    let base = format!("{id}.{}", B64.encode(Sha256::digest(&pk)));
    if h.get("X-Request-Proof").unwrap().to_str().unwrap() != request_proof(&base, &secret(&id, &pk)) {
        return StatusCode::UNAUTHORIZED;
    }
    m.lock().unwrap().keys.push((id, pk));
    StatusCode::OK
}

async fn signin(State(m): State<Mock>, h: HeaderMap, Json(b): Json<Value>) -> Response {
    let mut lm = m.lock().unwrap();
    if !signed(&mut lm, &h) || b["username"] != "owner@example.com" || b["password"] != lm.password.as_str() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({"accessToken": "access-1", "refreshToken": "refresh-1"})).into_response()
}

async fn policy(State(m): State<Mock>, h: HeaderMap) -> Response {
    let mut lm = m.lock().unwrap();
    if !signed(&mut lm, &h) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    lm.policy = false;
    StatusCode::OK.into_response()
}

async fn things(State(m): State<Mock>, h: HeaderMap) -> Response {
    let mut lm = m.lock().unwrap();
    if let Some(r) = refused(&mut lm, &h) {
        return r;
    }
    Json(json!([{"serialNumber": SERIAL, "type": "CoffeeMachine", "modelCode": "LINEAMICRA"}])).into_response()
}

fn entry(s: (f64, f64), max: f64) -> Value {
    json!({"doseIndex": "ByGroup", "seconds": {"In": s.0, "Out": s.1}, "secondsMin": {"In": 1, "Out": 1}, "secondsMax": {"In": max, "Out": max}, "secondsStep": {"In": 0.1, "Out": 0.1}})
}

async fn dashboard(State(m): State<Mock>, h: HeaderMap, Path(serial): Path<String>) -> Response {
    let mut lm = m.lock().unwrap();
    if let Some(r) = refused(&mut lm, &h) {
        return r;
    }
    if serial != SERIAL {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Away from the cloud, a Micra reports only its status (seen on a real one).
    if !lm.connected {
        return Json(json!({"serialNumber": SERIAL, "connected": false, "widgets": [{"code": "CMMachineStatus", "index": 1, "output": {"mode": "BrewingMode", "status": "Off"}}]})).into_response();
    }
    Json(json!({"serialNumber": SERIAL, "connected": lm.connected, "widgets": [
        {"code": "CMMachineStatus", "index": 1, "output": {"availableModes": ["BrewingMode", "StandBy"], "mode": lm.power, "status": if lm.power == "BrewingMode" { "PoweredOn" } else { "StandBy" }}},
        {"code": "CMCoffeeBoiler", "index": 1, "output": {"enabled": true, "status": "Ready", "targetTemperature": lm.coffee, "targetTemperatureMin": 80, "targetTemperatureMax": 100, "targetTemperatureStep": 0.1}},
        {"code": "CMSteamBoilerLevel", "index": 1, "output": {"enabled": lm.steam, "enabledSupported": true, "status": "Ready", "targetLevel": lm.level, "targetLevelSupported": true}},
        if lm.no_preinfusion {
            json!({"code": "CMPreBrewing", "index": 1, "output": {"availableModes": ["PreBrewing", "Disabled"], "mode": lm.mode,
                "times": {"PreBrewing": [entry(lm.prebrew, 9.0)]}, "doseIndexSupported": false}})
        } else {
            json!({"code": "CMPreBrewing", "index": 1, "output": {"availableModes": ["PreBrewing", "PreInfusion", "Disabled"], "mode": lm.mode,
                "times": {"PreBrewing": [entry(lm.prebrew, 9.0)], "PreInfusion": [entry(lm.preinfusion, 25.0)]}, "doseIndexSupported": false}})
        }]}))
    .into_response()
}

async fn command(State(m): State<Mock>, h: HeaderMap, Path((_, name)): Path<(String, String)>, Json(b): Json<Value>) -> Response {
    let mut lm = m.lock().unwrap();
    if let Some(r) = refused(&mut lm, &h) {
        return r;
    }
    lm.commands.push((name.clone(), b.clone()));
    match name.as_str() {
        "CoffeeMachinePreBrewingChangeMode" => lm.mode = b["mode"].as_str().unwrap().to_owned(),
        "CoffeeMachineChangeMode" => lm.power = b["mode"].as_str().unwrap().to_owned(),
        "CoffeeMachineSettingCoffeeBoilerTargetTemperature" => lm.coffee = b["targetTemperature"].as_f64().unwrap(),
        "CoffeeMachineSettingSteamBoilerEnabled" => lm.steam = b["enabled"].as_bool().unwrap(),
        "CoffeeMachineSettingSteamBoilerTargetLevel" => lm.level = b["targetLevel"].as_str().unwrap().to_owned(),
        "CoffeeMachineSettingSmartStandBy" => lm.standby = (b["enabled"].as_bool().unwrap(), b["minutes"].as_i64().unwrap(), b["after"].as_str().unwrap().to_owned()),
        "CoffeeMachinePreBrewingSettingTimes" => {
            let t = (b["times"]["In"].as_f64().unwrap(), b["times"]["Out"].as_f64().unwrap());
            if lm.mode == "PreBrewing" { lm.prebrew = t } else { lm.preinfusion = t }
        }
        _ => return StatusCode::BAD_REQUEST.into_response(),
    }
    Json(json!([{"id": "cmd-1", "status": "Pending"}])).into_response()
}

async fn scheduling(State(m): State<Mock>, h: HeaderMap) -> Response {
    let mut lm = m.lock().unwrap();
    if let Some(r) = refused(&mut lm, &h) {
        return r;
    }
    let (en, min, after) = lm.standby.clone();
    Json(json!({"bleAuthToken": "secret-ble", "smartStandBySupported": true, "smartStandBy": {"enabled": en, "minutes": min, "minutesMin": 1, "minutesMax": 240, "minutesStep": 1, "after": after},
        "earlyStartSupported": true, "earlyStart": {"enabled": false}, "smartWakeUpSleepSupported": false})).into_response()
}

async fn settings(State(m): State<Mock>, h: HeaderMap) -> Response {
    let mut lm = m.lock().unwrap();
    if let Some(r) = refused(&mut lm, &h) {
        return r;
    }
    Json(json!({"bleAuthToken": "secret-ble", "actualFirmwares": [{"type": "Machine", "buildVersion": "v1.17", "status": "Updated"}], "isPlumbedIn": false, "plumbInSupported": true, "wifiRssi": -62})).into_response()
}

async fn mock() -> (String, Mock) {
    let m: Mock = Arc::new(Mutex::new(Lm { password: "right".into(), connected: true, mode: "PreInfusion".into(), prebrew: (5.0, 5.0), preinfusion: (0.0, 4.0), power: "BrewingMode".into(), coffee: 93.0, steam: true, level: "Level2".into(), standby: (true, 30, "LastBrewing".into()), ..Default::default() }));
    let app = Router::new()
        .route("/auth/init", post(init))
        .route("/auth/signin", post(signin))
        .route("/users/policy", put(policy))
        .route("/things", get(things))
        .route("/things/{serial}/dashboard", get(dashboard))
        .route("/things/{serial}/scheduling", get(scheduling))
        .route("/things/{serial}/settings", get(settings))
        .route("/things/{serial}/command/{name}", post(command))
        .with_state(m.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    (url, m)
}

async fn call(app: &Router, method: &str, path: &str, token: &str, body: Option<Value>) -> (u16, Value) {
    let r = Request::builder().method(method).uri(path).header("Authorization", format!("Bearer {token}"));
    let req = match body {
        Some(b) => r.header("Content-Type", "application/json").body(Body::from(b.to_string())).unwrap(),
        None => r.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let s = res.status().as_u16();
    let b = res.into_body().collect().await.unwrap().to_bytes();
    (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

#[tokio::test]
async fn pre_brewing_through_la_marzocco() {
    let (url, lm) = mock().await;
    let pull = Pull::new(Store::memory().await.unwrap(), pull_media::Files::new(std::env::temp_dir().join(format!("pull-lm-{}", pull_domain::new_id()))));
    pull.set_lm_base(&url);
    let app = pull_http::router(pull.clone());
    let (_, phone) = pull.create_device(DeviceKind::Phone, "Phone").await.unwrap();
    let (_, hub) = pull.create_device(DeviceKind::Hub, "dev").await.unwrap();
    let m = pull.create_machine(&pull_service::MachineInput { name: Some("Micra".into()), ..Default::default() }).await.unwrap();
    let pe = |st: &Value| st["machine"]["pre_extraction"].clone();

    // No login: null, and a change is refused before anything is sent.
    let (_, st) = call(&app, "GET", "/hub/state", &hub, None).await;
    assert_eq!(pe(&st), Value::Null);
    let (s, b) = call(&app, "PUT", "/hub/machine/pre-extraction", &hub, Some(json!({"mode": "Disabled"}))).await;
    assert_eq!((s, b["error"].as_str()), (409, Some("not_configured")));

    // A wrong password: the hub learns why.
    let (s, _) = call(&app, "PUT", &format!("/api/v1/machines/{}/lm-login", m.id), &phone, Some(json!({"username": "owner@example.com", "password": "wrong"}))).await;
    assert_eq!(s, 200);
    let (_, st) = call(&app, "GET", "/hub/state", &hub, None).await;
    assert_eq!((pe(&st)["error"].as_str(), pe(&st)["mode"].clone()), (Some("signin"), Value::Null));

    // The right one: the serial is found and the setting read.
    let (s, b) = call(&app, "PUT", &format!("/api/v1/machines/{}/lm-login", m.id), &phone, Some(json!({"username": "owner@example.com", "password": "right"}))).await;
    assert_eq!(s, 200);
    assert!(!b.to_string().contains("right"), "the password never comes back: {b}");
    assert_eq!(b["lm_username"], "owner@example.com");
    let (_, st) = call(&app, "GET", "/hub/state", &hub, None).await;
    let v1 = st["version"].clone();
    let p = pe(&st);
    assert_eq!(p["mode"], "PreInfusion");
    assert_eq!(p["prebrew"], json!({"in": 5.0, "out": 5.0}));
    assert_eq!(p["preinfusion"], json!({"out": 4.0}));
    assert_eq!(p["limits"], json!({"prebrew": {"in": [1.0, 9.0], "out": [1.0, 9.0]}, "preinfusion": {"out": [1.0, 25.0]}}));
    assert_eq!((p["step"].as_f64(), p["error"].clone()), (Some(0.1), Value::Null));
    assert!(p["at"].as_i64().is_some());
    assert!(!st.to_string().contains("right"));

    // Reading again changes only "at", not the version.
    pull.refresh_pre_extraction(&m.id).await.unwrap();
    assert_eq!(call(&app, "GET", "/hub/state", &hub, None).await.1["version"], v1);

    // Pre-infusion time while pre-infusion is on.
    let (s, b) = call(&app, "PUT", "/hub/machine/pre-extraction", &hub, Some(json!({"preinfusion": {"out": 6.5}}))).await;
    assert_eq!(s, 200, "{b}");
    assert_eq!(b["preinfusion"], json!({"out": 6.5}));
    assert_eq!(lm.lock().unwrap().commands.last().unwrap().1, json!({"times": {"In": 0.0, "Out": 6.5}, "groupIndex": 1, "doseIndex": "ByGroup"}));

    // Mode and the new mode's times at once.
    let (s, b) = call(&app, "PUT", "/hub/machine/pre-extraction", &hub, Some(json!({"mode": "PreBrewing", "prebrew": {"in": 3.0, "out": 2.5}}))).await;
    assert_eq!(s, 200, "{b}");
    assert_eq!((b["mode"].as_str(), b["prebrew"].clone()), (Some("PreBrewing"), json!({"in": 3.0, "out": 2.5})));
    assert_ne!(call(&app, "GET", "/hub/state", &hub, None).await.1["version"], v1);

    // Refused here, nothing sent.
    let sent = lm.lock().unwrap().commands.len();
    for (body, code) in [
        (json!({"preinfusion": {"out": 5.0}}), "inactive_mode"),
        (json!({"prebrew": {"in": 10.0}}), "range"),
        (json!({"prebrew": {"out": 2.55}}), "range"),
        (json!({"mode": "Turbo"}), "range"),
        (json!({"speed": 3}), "range"),
    ] {
        let (s, b) = call(&app, "PUT", "/hub/machine/pre-extraction", &hub, Some(body.clone())).await;
        assert_eq!((s, b["error"].as_str()), (400, Some(code)), "{body}");
    }
    assert_eq!(lm.lock().unwrap().commands.len(), sent);

    // La Marzocco wants the policy accepted: reads say so; accepting fixes it.
    lm.lock().unwrap().policy = true;
    pull.refresh_pre_extraction(&m.id).await.unwrap_err();
    let (_, st) = call(&app, "GET", "/hub/state", &hub, None).await;
    assert_eq!((pe(&st)["error"].as_str(), pe(&st)["mode"].as_str()), (Some("policy"), Some("PreBrewing")), "last values stay");
    let (s, b) = call(&app, "PUT", "/hub/machine/pre-extraction", &hub, Some(json!({"mode": "Disabled"}))).await;
    assert_eq!((s, b["error"].as_str()), (502, Some("policy")));
    let (s, b) = call(&app, "POST", &format!("/api/v1/machines/{}/lm-policy", m.id), &phone, None).await;
    assert_eq!((s, b["error"].clone()), (200, Value::Null), "{b}");

    // The machine drops off La Marzocco's cloud.
    lm.lock().unwrap().connected = false;
    let (s, b) = call(&app, "PUT", "/hub/machine/pre-extraction", &hub, Some(json!({"mode": "Disabled"}))).await;
    assert_eq!((s, b["error"].as_str()), (502, Some("offline")));
    let p = pe(&call(&app, "GET", "/hub/state", &hub, None).await.1);
    assert_eq!((p["error"].as_str(), p["mode"].as_str()), (Some("offline"), Some("PreBrewing")), "the last values stay");

    // A Micra that isn't plumbed in offers no pre-infusion: none shown.
    {
        let mut l = lm.lock().unwrap();
        l.connected = true;
        l.no_preinfusion = true;
    }
    pull.refresh_pre_extraction(&m.id).await.unwrap();
    let p = pe(&call(&app, "GET", "/hub/state", &hub, None).await.1);
    assert_eq!((p["modes"].clone(), p["preinfusion"].clone(), p["limits"]["preinfusion"].clone()), (json!(["PreBrewing", "Disabled"]), Value::Null, Value::Null));
    assert_eq!(p["prebrew"], json!({"in": 3.0, "out": 2.5}));

    // Every request was signed with the registered key.
    assert_eq!(lm.lock().unwrap().bad_signatures, 0);
    assert_eq!(lm.lock().unwrap().keys.len(), 1, "registered once");

    // Removing the login: null again, and the password is gone.
    let (s, _) = call(&app, "DELETE", &format!("/api/v1/machines/{}/lm-login", m.id), &phone, None).await;
    assert_eq!(s, 204);
    let gone = pull.machine(&m.id).await.unwrap();
    assert!(gone.lm_password.is_none() && !format!("{gone:?}").contains("right"));
    assert_eq!(pe(&call(&app, "GET", "/hub/state", &hub, None).await.1), Value::Null);
}

#[tokio::test]
async fn machine_settings_through_la_marzocco() {
    let (url, lm) = mock().await;
    let pull = Pull::new(Store::memory().await.unwrap(), pull_media::Files::new(std::env::temp_dir().join(format!("pull-lm-{}", pull_domain::new_id()))));
    pull.set_lm_base(&url);
    let app = pull_http::router(pull.clone());
    let (_, phone) = pull.create_device(DeviceKind::Phone, "Phone").await.unwrap();
    let m = pull.create_machine(&pull_service::MachineInput { name: Some("Micra".into()), ..Default::default() }).await.unwrap();
    call(&app, "PUT", &format!("/api/v1/machines/{}/lm-login", m.id), &phone, Some(json!({"username": "owner@example.com", "password": "right"}))).await;
    let base = format!("/api/v1/machines/{}", m.id);

    let (s, v) = call(&app, "GET", &format!("{base}/settings?fresh=true"), &phone, None).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!((v["connected"].clone(), v["status"]["mode"].clone(), v["coffee_boiler"]["target"].clone()), (json!(true), json!("BrewingMode"), json!(93.0)));
    assert_eq!((v["steam_boiler"]["level"].clone(), v["smart_standby"]["minutes"].clone(), v["plumb_in"]["on"].clone()), (json!("Level2"), json!(30), json!(false)));
    assert_eq!(v["firmware"][0]["version"], "v1.17");
    assert!(!v.to_string().contains("secret-ble"), "secrets never stored or shown");

    // Several at once, each confirmed by reading back.
    let (s, v) = call(&app, "PUT", &format!("{base}/settings"), &phone, Some(json!({"coffee_target": 94.5, "steam_level": "Level3", "smart_standby": {"minutes": 45}}))).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!((v["coffee_boiler"]["target"].clone(), v["steam_boiler"]["level"].clone(), v["smart_standby"]["minutes"].clone()), (json!(94.5), json!("Level3"), json!(45)));
    assert_eq!(lm.lock().unwrap().standby, (true, 45, "LastBrewing".to_owned()), "unchanged parts sent as they were");

    // Refused here, nothing sent.
    let sent = lm.lock().unwrap().commands.len();
    for body in [json!({"coffee_target": 120.0}), json!({"coffee_target": 93.05}), json!({"steam_level": "Level9"}), json!({"smart_standby": {"minutes": 0}}), json!({"speed": 1})] {
        let (s, b) = call(&app, "PUT", &format!("{base}/settings"), &phone, Some(body.clone())).await;
        assert_eq!((s, b["error"].as_str()), (400, Some("range")), "{body}");
    }
    assert_eq!(lm.lock().unwrap().commands.len(), sent);

    // Standby, then the machine goes away: changes wait for it.
    let (s, v) = call(&app, "PUT", &format!("{base}/settings"), &phone, Some(json!({"power": false}))).await;
    assert_eq!((s, v["status"]["mode"].clone()), (200, json!("StandBy")));
    lm.lock().unwrap().connected = false;
    let (s, b) = call(&app, "PUT", &format!("{base}/settings"), &phone, Some(json!({"power": true}))).await;
    assert_eq!((s, b["error"].as_str()), (502, Some("offline")));
    let (_, v) = call(&app, "GET", &format!("{base}/settings"), &phone, None).await;
    assert_eq!((v["connected"].clone(), v["coffee_boiler"]["target"].clone()), (json!(false), json!(94.5)), "last values stay");
    assert_eq!(lm.lock().unwrap().bad_signatures, 0);
}

/// The hub's own code (pull-core `preext`, pull-hub 28e8047) reads what
/// this server sends and writes what it accepts.
#[tokio::test]
async fn the_hub_reads_and_changes_pre_extraction() {
    use pull_core::preext::{PreChange, PreError as HubError, PreMode, put_outcome};
    let (url, lm) = mock().await;
    lm.lock().unwrap().no_preinfusion = true; // as the real Micra on its tank
    let pull = Pull::new(Store::memory().await.unwrap(), pull_media::Files::new(std::env::temp_dir().join(format!("pull-lm-{}", pull_domain::new_id()))));
    pull.set_lm_base(&url);
    let app = pull_http::router(pull.clone());
    let (_, hub) = pull.create_device(DeviceKind::Hub, "dev").await.unwrap();
    let m = pull.create_machine(&pull_service::MachineInput { name: Some("Micra".into()), ..Default::default() }).await.unwrap();
    let state = |app: Router, hub: String| async move {
        let res = app.oneshot(Request::get("/hub/state").header("Authorization", format!("Bearer {hub}")).body(Body::empty()).unwrap()).await.unwrap();
        let b = res.into_body().collect().await.unwrap().to_bytes();
        pull_core::api::HubState::parse(&b).expect("the hub parses the state")
    };

    // No login: nothing to offer.
    assert!(state(app.clone(), hub.clone()).await.pre_extraction().is_none());
    let put = |app: Router, hub: String, c: PreChange| async move {
        let res = app.oneshot(Request::put("/hub/machine/pre-extraction").header("Authorization", format!("Bearer {hub}")).header("Content-Type", "application/json").body(Body::from(c.json())).unwrap()).await.unwrap();
        let s = res.status().as_u16();
        let b = res.into_body().collect().await.unwrap().to_bytes();
        put_outcome(Some(s), &b)
    };
    assert!(put(app.clone(), hub.clone(), PreChange::Mode(PreMode::Disabled)).await.is_err());

    pull.set_lm_login(&m.id, Some(("owner@example.com", "right"))).await.unwrap();
    let p = state(app.clone(), hub.clone()).await.pre_extraction().expect("offered");
    assert_eq!(p.mode, Some(PreMode::PreInfusion), "the stand-in starts there");
    assert_eq!(p.modes(), vec![PreMode::Disabled, PreMode::PreBrewing], "no pre-infusion on the tank");
    assert!(p.preinfusion.is_none());
    assert_eq!((p.prebrew_in.unwrap().value, p.prebrew_in.unwrap().min, p.prebrew_in.unwrap().max, p.step), (50, 10, 90, 1));

    // The hub's own request bodies.
    let p = put(app.clone(), hub.clone(), PreChange::Mode(PreMode::PreBrewing)).await.expect("mode");
    assert_eq!(p.mode, Some(PreMode::PreBrewing));
    let p = put(app.clone(), hub.clone(), PreChange::Prebrew { in_: 32, out: 18 }).await.expect("times");
    assert_eq!((p.prebrew_in.unwrap().value, p.prebrew_out.unwrap().value), (32, 18));
    // Pre-infusion while pre-brewing: refused, as the hub expects.
    assert!(put(app.clone(), hub.clone(), PreChange::Preinfusion(40)).await.is_err());

    // Switched off: the hub's "offline", last values kept.
    lm.lock().unwrap().connected = false;
    assert_eq!(put(app.clone(), hub.clone(), PreChange::Mode(PreMode::Disabled)).await.unwrap_err(), HubError::Offline);
    let p = state(app.clone(), hub.clone()).await.pre_extraction().expect("still offered");
    assert_eq!((p.error, p.prebrew_in.unwrap().value), (Some(HubError::Offline), 32));
}
