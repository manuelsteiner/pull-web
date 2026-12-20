//! The hub contract (pull-hub/docs/hub-api.md), checked with the hub's own
//! code: `pull_core::api::request` builds the bodies the firmware sends,
//! `HubState::parse`, `Sse` and `bag::decode_png` read what the server answers,
//! and `api::outcome` must map every status to the queue action the contract
//! promises. Mirrors pull-hub/backend/tests/test_hub_api.py.

use std::time::Duration;

use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use pull_core::{
    api::{self, HubState, Method, Outcome, Sse},
    queue::{Op, ShotId, ShotRecord, StoppedBy},
};
use pull_service::Pull;
use pull_store::{BeanInput, BrewEdit, PrepEntry, Store};
use serde_json::{Value, json};
use tower::ServiceExt;

struct T {
    app: Router,
    pull: Pull,
    kitchen: String,
    office: String,
    kitchen_id: String,
}

async fn setup() -> T {
    let store = Store::memory().await.unwrap();
    let dir = std::env::temp_dir().join(format!("pull-http-test-{}", pull_domain::new_id()));
    let pull = Pull::new(store, pull_media::Files::new(dir));
    let (k, kitchen) = pull.create_hub("kitchen", 3600, "CET-1CEST,M3.5.0,M10.5.0/3").await.unwrap();
    let (_, office) = pull.create_hub("office", 0, "").await.unwrap();
    pull.set_hub_tz("office", "EST5EDT,M3.2.0,M11.1.0").await.unwrap();
    T { app: pull_http::router(pull.clone()), pull, kitchen, office, kitchen_id: k.id }
}

impl T {
    async fn req(&self, method: &str, path: &str, token: Option<&str>, body: Option<String>) -> (u16, Vec<u8>) {
        let mut r = Request::builder().method(method).uri(path);
        if let Some(t) = token {
            r = r.header("Authorization", format!("Bearer {t}"));
        }
        let req = match body {
            Some(b) => r.header("Content-Type", "application/json").body(Body::from(b)).unwrap(),
            None => r.body(Body::empty()).unwrap(),
        };
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status().as_u16();
        (status, res.into_body().collect().await.unwrap().to_bytes().to_vec())
    }

    /// Send a queued operation exactly as the firmware does.
    async fn op(&self, token: &str, op: &Op) -> (u16, Value) {
        let r = api::request(op);
        let m = match r.method {
            Method::Post => "POST",
            Method::Patch => "PATCH",
        };
        let (s, b) = self.req(m, &r.path, Some(token), Some(r.body)).await;
        (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
    }

    async fn state(&self, token: &str) -> HubState {
        let (s, b) = self.req("GET", "/hub/state", Some(token), None).await;
        assert_eq!(s, 200);
        HubState::parse(&b).expect("the hub parses the state")
    }

    async fn bean(&self, name: &str, origin: &str, target: i64) -> String {
        let b = self
            .pull
            .create_bean(&BeanInput { name: Some(name.into()), origin: Some(origin.into()), target_g: Some(target), ..Default::default() }, None)
            .await
            .unwrap();
        b.row.id
    }
}

fn shot(bean: Option<&str>, started: Option<i64>, stopped_by: StoppedBy) -> (ShotId, Op) {
    let id = ShotId::parse(&pull_domain::new_id()).unwrap();
    let op = Op::Create(ShotRecord {
        id: id.clone(),
        started_at: started,
        duration_ds: 286,
        yield_dg: None,
        target_g: Some(36),
        bean_id: bean.map(str::to_owned),
        stopped_by,
        source: None,
        pre_brew: None,
        boiler: None,
    });
    (id, op)
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([200, 120, 220, 0]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[tokio::test]
async fn routes_need_a_hub_token() {
    let t = setup().await;
    for (m, p) in [("GET", "/hub/state"), ("POST", "/hub/shots"), ("PATCH", "/hub/shots/abcdefghij12345"), ("GET", "/hub/events")] {
        assert_eq!(t.req(m, p, None, None).await.0, 401, "{p}");
        assert_eq!(t.req(m, p, Some("nope"), None).await.0, 401, "{p}");
        assert_eq!(api::outcome(Some(401)), Outcome::Unauthorized);
    }
    // A phone token is not a hub token.
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    assert_eq!(t.req("GET", "/hub/state", Some(&phone), None).await.0, 401);
}

#[tokio::test]
async fn state_beans_pick_and_time_zone() {
    let t = setup().await;
    let gatomboya = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let santa = t.bean("Santa Bárbara", "Colombia, washed", 34).await;
    let old = t.bean("Old bag", "", 30).await;
    t.pull.archive_bean(&old, true, None).await.unwrap();
    for at in [1790000000, 1790003600] {
        let (_, op) = shot(Some(&santa), Some(at), StoppedBy::Stopper);
        assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    }
    t.pull.store().set_pick(&t.kitchen_id, Some(&gatomboya), 1795158000, None).await.unwrap();

    let (s, _) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    assert_eq!(s, 200);
    let st = t.state(&t.kitchen).await;
    assert_eq!(st.tz_offset_s, 3600);
    assert_eq!(st.tz, "CET-1CEST,M3.5.0,M10.5.0/3");
    assert_eq!(t.state(&t.office).await.tz, "EST5EDT,M3.2.0,M11.1.0");
    let names: Vec<_> = st.beans.iter().map(|b| b.name.as_str()).collect();
    assert!(!names.contains(&"Old bag"), "archived");
    let by = |n: &str| st.beans.iter().find(|b| b.name == n).unwrap().clone();
    assert_eq!(by("Santa Bárbara").last_pulled_at, Some(1790003600));
    assert_eq!(by("Gatomboya").last_pulled_at, None);
    assert_eq!(by("Gatomboya").target_g, 36);
    assert!(by("Gatomboya").added_at.is_some());
    assert_eq!(st.pick().map(|p| (p.bean_id, p.at)), Some((gatomboya.clone(), 1795158000)));
    assert!((st.server_time - pull_service::now()).abs() < 5);
    // The bean ids work as the hub's bag cache keys.
    assert!(pull_core::bag::cache_name(&gatomboya, "x").is_some());
}

#[tokio::test]
async fn firmware_header_is_stored() {
    let t = setup().await;
    let req = Request::builder().uri("/hub/state").header("Authorization", format!("Bearer {}", t.kitchen)).header("X-Firmware-Version", "0.1.0").body(Body::empty()).unwrap();
    assert_eq!(t.app.clone().oneshot(req).await.unwrap().status(), 200);
    let d = t.pull.store().device(&t.kitchen_id).await.unwrap();
    assert_eq!(d.version.as_deref(), Some("0.1.0"));
    assert!(d.last_seen_at.is_some());
}

/// A pick lasts until the next shot, as on the hub (`Carousel::build`): a
/// shot pulled at or after it clears it; one from before (a late upload)
/// doesn't, nor does one without a bag.
#[tokio::test]
async fn the_next_shot_uses_up_the_pick() {
    let t = setup().await;
    let gatomboya = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let santa = t.bean("Santa Bárbara", "Colombia, washed", 34).await;
    let pick_at = 1795158000;
    t.pull.store().set_pick(&t.kitchen_id, Some(&gatomboya), pick_at, None).await.unwrap();
    let mut events = t.pull.subscribe();
    let (_, op) = shot(Some(&santa), Some(pick_at - 60), StoppedBy::Stopper);
    assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    let (_, op) = shot(None, Some(pick_at + 60), StoppedBy::Stopper);
    assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    assert_eq!(t.pull.store().hub(&t.kitchen_id).await.unwrap().pick_bean_id.as_deref(), Some(gatomboya.as_str()));
    assert!(t.state(&t.kitchen).await.pick().is_some());
    let (_, op) = shot(Some(&santa), Some(pick_at + 120), StoppedBy::Stopper);
    assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    let h = t.pull.store().hub(&t.kitchen_id).await.unwrap();
    assert_eq!((h.pick_bean_id, h.pick_at), (None, Some(pick_at)));
    assert!(t.state(&t.kitchen).await.pick().is_none());
    let mut told = false;
    while let Ok(e) = events.try_recv() {
        told |= matches!(e, pull_service::Event::PickChanged(ref h) if *h == t.kitchen_id);
    }
    assert!(told, "the hub is told");
    // A hub's late swipe from before that shot doesn't come back either.
    let body = json!({ "bean_id": gatomboya, "at": pick_at + 90 });
    assert_eq!(t.req("PUT", "/hub/pick", Some(&t.kitchen), Some(body.to_string())).await.0, 200);
    assert!(t.pull.store().hub(&t.kitchen_id).await.unwrap().pick_bean_id.is_none());
}

#[tokio::test]
async fn battery_headers_are_stored() {
    let t = setup().await;
    let get = |headers: &[(&str, &str)]| {
        let mut b = Request::builder().uri("/hub/state").header("Authorization", format!("Bearer {}", t.kitchen));
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        b.body(Body::empty()).unwrap()
    };
    // Older firmware: nothing reported.
    assert_eq!(t.app.clone().oneshot(get(&[])).await.unwrap().status(), 200);
    let h = t.pull.store().hub(&t.kitchen_id).await.unwrap();
    assert_eq!((h.battery_percent, h.power.as_deref(), h.battery_at), (None, None, None));
    assert_eq!(t.app.clone().oneshot(get(&[("X-Battery", "73"), ("X-Power", "charging")])).await.unwrap().status(), 200);
    let h = t.pull.store().hub(&t.kitchen_id).await.unwrap();
    assert_eq!((h.battery_percent, h.power.as_deref()), (Some(73), Some("charging")));
    assert!(h.battery_at.is_some());
    // No headers keep the last report; odd values are dropped, never the request.
    assert_eq!(t.app.clone().oneshot(get(&[])).await.unwrap().status(), 200);
    assert_eq!(t.pull.store().hub(&t.kitchen_id).await.unwrap().battery_percent, Some(73));
    assert_eq!(t.app.clone().oneshot(get(&[("X-Battery", "140"), ("X-Power", "battery")])).await.unwrap().status(), 200);
    let h = t.pull.store().hub(&t.kitchen_id).await.unwrap();
    assert_eq!((h.battery_percent, h.power.as_deref()), (None, Some("battery")));
}

#[tokio::test]
async fn version_changes_with_the_content_only() {
    let t = setup().await;
    let b = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let v1 = t.state(&t.office).await.version;
    assert_eq!(t.state(&t.office).await.version, v1);
    t.pull.update_bean(&b, &BeanInput { target_g: Some(37), ..Default::default() }, None).await.unwrap();
    assert_ne!(t.state(&t.office).await.version, v1);
}

#[tokio::test]
async fn bag_images() {
    let t = setup().await;
    let bean = t.bean("Forever", "Peru & Guatemala, blend", 36).await;
    let plain = t.bean("Plain", "", 36).await;
    t.pull.add_image(&bean, png(400, 600), true).await.unwrap();
    let st = t.state(&t.office).await;
    let images = st.images();
    assert!(!images.iter().any(|(id, _)| id == &plain));
    let path = images.iter().find(|(id, _)| id == &bean).unwrap().1.clone();
    assert!(path.starts_with(&format!("/hub/beans/{bean}/image?v=")), "{path}");
    let (s, data) = t.req("GET", &path, Some(&t.office), None).await;
    assert_eq!(s, 200);
    let bag = pull_core::bag::decode_png(&data).expect("the hub decodes it");
    assert!(bag.w <= 132 && bag.h == 112, "{}x{}", bag.w, bag.h); // 400 x 600 fitted by height
    assert_eq!(t.req("GET", &path, None, None).await.0, 401);
    assert_eq!(t.req("GET", &format!("/hub/beans/{plain}/image"), Some(&t.office), None).await.0, 404);
    // A new upload changes the path and the version.
    t.pull.add_image(&bean, png(50, 50), true).await.unwrap();
    let st2 = t.state(&t.office).await;
    assert_ne!(st2.images().iter().find(|(id, _)| id == &bean).unwrap().1, path);
    assert_ne!(st2.version, st.version);
}

#[tokio::test]
async fn create_is_idempotent_per_hub() {
    let t = setup().await;
    let bean = t.bean("Kigeyo", "Rwanda, washed", 38).await;
    let (id, op) = shot(Some(&bean), Some(1790000000), StoppedBy::Stopper);
    let (s, b) = t.op(&t.kitchen, &op).await;
    assert_eq!((s, b), (201, json!({ "id": id.as_str(), "created": true, "bean_missing": false })));
    assert_eq!(api::outcome(Some(s)), Outcome::Ack);
    let (s, b) = t.op(&t.kitchen, &op).await;
    assert_eq!((s, b), (200, json!({ "id": id.as_str(), "created": false })));
    let (s, _) = t.op(&t.office, &op).await;
    assert_eq!(s, 409);
    assert_eq!(api::outcome(Some(s)), Outcome::Reject);
    let rec = t.pull.shot(id.as_str()).await.unwrap();
    assert_eq!(rec.device_id.as_deref(), Some(t.kitchen_id.as_str()));
    assert_eq!((rec.bean_id.as_deref(), rec.duration_ds, rec.started_at), (Some(bean.as_str()), 286, Some(1790000000)));
    assert_eq!(rec.yield_dg, None); // unknown
    // stopped_by "stopper": ended auto, source unknown (old firmware).
    assert_eq!((rec.ended.as_deref(), rec.source.as_deref()), (Some("auto"), None));
}

#[tokio::test]
async fn unknown_bean_is_dropped_not_rejected() {
    let t = setup().await;
    let (id, op) = shot(Some("doesnotexist123"), None, StoppedBy::Stopper);
    let (s, b) = t.op(&t.kitchen, &op).await;
    assert_eq!((s, b["bean_missing"].clone()), (201, json!(true)));
    assert_eq!(t.pull.shot(id.as_str()).await.unwrap().bean_id, None);
}

#[tokio::test]
async fn stopped_by_maps_to_source_and_ended() {
    let t = setup().await;
    for (by, source, ended) in [(StoppedBy::Hub, Some("hub"), "manual"), (StoppedBy::Paddle, Some("paddle"), "manual")] {
        let (id, op) = shot(None, None, by);
        assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
        let s = t.pull.shot(id.as_str()).await.unwrap();
        assert_eq!((s.source.as_deref(), s.ended.as_deref()), (source, Some(ended)));
    }
    // The new fields (next hub release) are accepted too and win.
    let id = pull_domain::new_id();
    let body = json!({ "id": id, "started_at": 1790000000, "duration_ds": 250, "yield_dg": null, "target_g": 36,
                       "bean_id": null, "source": "hub", "ended": "auto" });
    assert_eq!(t.req("POST", "/hub/shots", Some(&t.kitchen), Some(body.to_string())).await.0, 201);
    let s = t.pull.shot(&id).await.unwrap();
    assert_eq!((s.source.as_deref(), s.ended.as_deref()), (Some("hub"), Some("auto")));
    // A hub can't claim a phone start.
    let body = json!({ "id": pull_domain::new_id(), "duration_ds": 250, "source": "phone", "ended": "auto" });
    assert_eq!(t.req("POST", "/hub/shots", Some(&t.kitchen), Some(body.to_string())).await.0, 400);
}

#[tokio::test]
async fn validation() {
    let t = setup().await;
    let base = || json!({ "id": pull_domain::new_id(), "started_at": 1790000000, "duration_ds": 286, "yield_dg": null,
                          "target_g": 36, "bean_id": null, "stopped_by": "stopper" });
    let mut bad = Vec::new();
    for (k, v) in [("id", json!("TOO-SHORT")), ("stopped_by", json!("hand")), ("duration_ds", json!(-1)), ("duration_ds", json!(1.5)), ("bean_id", json!(5))] {
        let mut b = base();
        b[k] = v;
        bad.push(b);
    }
    let mut b = base();
    b.as_object_mut().unwrap().remove("duration_ds");
    bad.push(b);
    for b in bad {
        let s = t.req("POST", "/hub/shots", Some(&t.kitchen), Some(b.to_string())).await.0;
        assert_eq!(s, 400, "{b}");
        assert_eq!(api::outcome(Some(s)), Outcome::Reject);
    }
}

#[tokio::test]
async fn patch_bean_and_yield() {
    let t = setup().await;
    let bean = t.bean("Kigeyo", "Rwanda, washed", 38).await;
    let (id, op) = shot(None, None, StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let (s, b) = t.op(&t.kitchen, &Op::SetBean { id: id.clone(), bean_id: Some(bean.clone()) }).await;
    assert_eq!((s, b["bean_missing"].clone()), (200, json!(false)));
    t.op(&t.kitchen, &Op::SetYield { id: id.clone(), yield_dg: 362 }).await;
    let rec = t.pull.shot(id.as_str()).await.unwrap();
    assert_eq!((rec.bean_id.as_deref(), rec.yield_dg), (Some(bean.as_str()), Some(362)));
    t.op(&t.kitchen, &Op::SetBean { id: id.clone(), bean_id: None }).await;
    assert_eq!(t.pull.shot(id.as_str()).await.unwrap().bean_id, None);
}

#[tokio::test]
async fn dose_from_the_bean_grind_from_the_last_shot() {
    let t = setup().await;
    let bean = t
        .pull
        .create_bean(&BeanInput { name: Some("Forever".into()), origin: Some("Peru & Guatemala, blend".into()), roaster: Some("Example Roasters".into()), target_g: Some(36), dose_dg: Some(Some(185)), bag_g: Some(Some(500)), ..Default::default() }, None)
        .await
        .unwrap()
        .row
        .id;
    let other = t.bean("Kigeyo", "Rwanda, washed", 38).await;
    let (first, op) = shot(Some(&bean), Some(1790000000), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let rec = t.pull.shot(first.as_str()).await.unwrap();
    assert_eq!((rec.dose_dg, rec.grind.as_str(), rec.rating), (Some(185), "", None));
    // Set on the web after the first shot; the next shot carries it over.
    t.pull.edit_shot(first.as_str(), &BrewEdit { grind: Some("2.5".into()), rating: Some(Some(4)), note: Some("a bit sour".into()), ..Default::default() }, None).await.unwrap();
    let (second, op) = shot(Some(&bean), Some(1790003600), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    assert_eq!(t.pull.shot(second.as_str()).await.unwrap().grind, "2.5");
    // Switching beans keeps the latest grind; dose still comes from the bean.
    let (late, op) = shot(None, None, StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    t.op(&t.kitchen, &Op::SetBean { id: late.clone(), bean_id: Some(other.clone()) }).await;
    assert_eq!(t.pull.shot(late.as_str()).await.unwrap().grind, "2.5");
    // The hub's correction updates dose but keeps the shot's grind.
    t.op(&t.kitchen, &Op::SetBean { id: late.clone(), bean_id: Some(bean.clone()) }).await;
    let rec = t.pull.shot(late.as_str()).await.unwrap();
    assert_eq!((rec.dose_dg, rec.grind.as_str()), (Some(185), "2.5"));
}

#[tokio::test]
async fn a_hand_typed_grind_survives_a_hub_correction() {
    let t = setup().await;
    let a = t.bean("A", "", 36).await;
    let b = t.bean("B", "", 36).await;
    let (id, op) = shot(Some(&a), None, StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    t.pull.edit_shot(id.as_str(), &BrewEdit { grind: Some("3.1".into()), ..Default::default() }, None).await.unwrap();
    t.op(&t.kitchen, &Op::SetBean { id: id.clone(), bean_id: Some(b) }).await;
    assert_eq!(t.pull.shot(id.as_str()).await.unwrap().grind, "3.1");
}

#[tokio::test]
async fn a_new_shot_takes_the_latest_setting_across_bags() {
    let t = setup().await;
    let mk = |roaster: &str| BeanInput { name: Some("Zarza Bloom".into()), origin: Some("Colombia".into()), roaster: Some(roaster.into()), target_g: Some(36), ..Default::default() };
    let old_bag = t.pull.create_bean(&mk("Example Roasters"), None).await.unwrap().row.id;
    let (s, op) = shot(Some(&old_bag), Some(1790000000), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    t.pull.edit_shot(s.as_str(), &BrewEdit { grind: Some("1.8".into()), ..Default::default() }, None).await.unwrap();
    let new_bag = t.pull.create_bean(&mk("Example Roasters"), None).await.unwrap().row.id;
    let stranger_bag = t.pull.create_bean(&mk("Little Drum"), None).await.unwrap().row.id;
    let (first, op) = shot(Some(&new_bag), Some(1790003600), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let (stranger, op) = shot(Some(&stranger_bag), Some(1790007200), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    assert_eq!(t.pull.shot(first.as_str()).await.unwrap().grind, "1.8");
    assert_eq!(t.pull.shot(stranger.as_str()).await.unwrap().grind, "1.8");
    t.pull.edit_shot(stranger.as_str(), &BrewEdit { grind: Some("2.2".into()), ..Default::default() }, None).await.unwrap();

    let (returning, op) = shot(Some(&old_bag), Some(1790010800), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    assert_eq!(t.pull.shot(returning.as_str()).await.unwrap().grind, "2.2");

    t.op(&t.kitchen, &Op::SetBean { id: first.clone(), bean_id: Some(stranger_bag.clone()) }).await;
    assert_eq!(t.pull.shot(first.as_str()).await.unwrap().grind, "1.8");
    let corrected = t.pull.edit_shot(returning.as_str(), &BrewEdit { bean_id: Some(Some(stranger_bag)), ..Default::default() }, None).await.unwrap();
    assert_eq!(corrected.grind, "2.2");
}

#[tokio::test]
async fn patch_is_limited_to_own_shots() {
    let t = setup().await;
    let (id, op) = shot(None, None, StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let p = format!("/hub/shots/{}", id.as_str());
    assert_eq!(t.req("PATCH", &p, Some(&t.office), Some(r#"{"yield_dg":1}"#.into())).await.0, 404);
    assert_eq!(t.req("PATCH", "/hub/shots/zzzzzzzzzzzzzzz", Some(&t.kitchen), Some(r#"{"yield_dg":1}"#.into())).await.0, 404);
    assert_eq!(t.req("PATCH", &p, Some(&t.kitchen), Some(r#"{"yield_dg":-3}"#.into())).await.0, 400);
    assert_eq!(api::outcome(Some(404)), Outcome::Reject);
}

#[tokio::test]
async fn sse_reports_changes() {
    let t = setup().await;
    let req = Request::builder().uri("/hub/events").header("Authorization", format!("Bearer {}", t.office)).body(Body::empty()).unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.headers()["content-type"], "text/event-stream");
    let mut body = res.into_body();
    let mut sse = Sse::default();
    let mut buf = String::new();
    // Read events with the hub's own parser.
    async fn next_state(body: &mut Body, sse: &mut Sse, buf: &mut String) -> String {
        loop {
            if let Some(pos) = buf.find('\n') {
                let line: String = buf.drain(..=pos).collect();
                if let Some((ev, data)) = sse.line(line.trim_end_matches('\n')) {
                    assert_eq!(ev, "state");
                    return serde_json::from_str::<Value>(&data).unwrap()["version"].as_str().unwrap().to_owned();
                }
                continue;
            }
            let frame = tokio::time::timeout(Duration::from_secs(5), body.frame()).await.expect("event in time").unwrap().unwrap();
            buf.push_str(std::str::from_utf8(&frame.into_data().unwrap()).unwrap());
        }
    }
    let v1 = next_state(&mut body, &mut sse, &mut buf).await;
    assert!(t.pull.hub_online(&t.pull.store().hub_by_name("office").await.unwrap().id));
    t.bean("Hartume", "Ethiopia, natural", 40).await;
    let t0 = std::time::Instant::now();
    let v2 = next_state(&mut body, &mut sse, &mut buf).await;
    assert_ne!(v1, v2);
    assert!(t0.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn the_hub_posts_its_swipe_last_change_wins() {
    let t = setup().await;
    let a = t.bean("A", "", 36).await;
    let b = t.bean("B", "", 40).await;
    let put = |bean: &str, at: i64| json!({ "bean_id": bean, "at": at }).to_string();
    let (s, r) = t.req("PUT", "/hub/pick", Some(&t.kitchen), Some(put(&a, 2000))).await;
    assert_eq!(s, 200);
    assert_eq!(serde_json::from_slice::<Value>(&r).unwrap()["applied"], json!(true));
    // An older swipe (queued while offline) loses against a newer pick.
    let (_, r) = t.req("PUT", "/hub/pick", Some(&t.kitchen), Some(put(&b, 1000))).await;
    let r: Value = serde_json::from_slice(&r).unwrap();
    assert_eq!((r["applied"].clone(), r["pick"]["bean_id"].clone()), (json!(false), json!(a)));
    assert_eq!(t.state(&t.kitchen).await.pick().unwrap().bean_id, a);
    assert_eq!(t.req("PUT", "/hub/pick", Some(&t.kitchen), Some(put("doesnotexist123", 3000))).await.0, 404);
}

#[tokio::test]
async fn a_web_bean_correction_keeps_typed_values() {
    let t = setup().await;
    let a = t.pull.create_bean(&BeanInput { name: Some("A".into()), dose_dg: Some(Some(180)), ..Default::default() }, None).await.unwrap().row.id;
    let b = t.pull.create_bean(&BeanInput { name: Some("B".into()), dose_dg: Some(Some(200)), ..Default::default() }, None).await.unwrap().row.id;
    let (id, op) = shot(Some(&a), None, StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    t.pull.edit_shot(id.as_str(), &BrewEdit { grind: Some("2.0".into()), ..Default::default() }, None).await.unwrap();
    let s = t.pull.edit_shot(id.as_str(), &BrewEdit { bean_id: Some(Some(b)), ..Default::default() }, None).await.unwrap();
    // Dose was never typed: it follows the new bean. Grind was typed: it stays.
    assert_eq!((s.dose_dg, s.grind.as_str()), (Some(200), "2.0"));
}

/// The machine and its BLE token ride along in the state; the hub's parser
/// still reads it, and a new token changes the version (the hub refetches).
#[tokio::test]
async fn the_state_carries_the_machine_token() {
    let t = setup().await;
    let (_, raw) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    let v: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(v["machine"], Value::Null);
    let before = t.state(&t.kitchen).await.version;

    let token = "k".repeat(64);
    let m = t
        .pull
        .create_machine(&pull_service::MachineInput { name: Some("Micra".into()), model: Some("Linea Micra".into()), ble_token: Some(Some(token.clone())), ..Default::default() })
        .await
        .unwrap();
    let (_, raw) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    let v: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(v["machine"]["id"], m.id.as_str());
    assert_eq!(v["machine"]["ble_token"], token.as_str());
    let with = t.state(&t.kitchen).await.version;
    assert_ne!(before, with);

    t.pull.update_machine(&m.id, &pull_service::MachineInput { ble_token: Some(Some("n".repeat(64))), ..Default::default() }).await.unwrap();
    assert_ne!(t.state(&t.kitchen).await.version, with);

    // Two machines: only a hub that picked one gets it.
    let other = t.pull.create_machine(&pull_service::MachineInput { name: Some("Second".into()), ..Default::default() }).await.unwrap();
    let (_, raw) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    assert_eq!(serde_json::from_slice::<Value>(&raw).unwrap()["machine"], Value::Null);
    t.pull.set_hub_machine(&t.kitchen_id, Some(&other.id)).await.unwrap();
    let (_, raw) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    let v: Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!((v["machine"]["name"].as_str(), &v["machine"]["ble_token"]), (Some("Second"), &Value::Null));
    let (_, raw) = t.req("GET", "/hub/state", Some(&t.office), None).await;
    assert_eq!(serde_json::from_slice::<Value>(&raw).unwrap()["machine"], Value::Null);
}

/// The weight curve: a PATCH after the shot's POST (or on the POST itself).
/// A bad curve is `samples_ignored`, never a 400 that would drop the shot.
#[tokio::test]
async fn weight_curves_ride_along_and_never_cost_the_shot() {
    let t = setup().await;
    let id = pull_domain::new_id();
    let (s, b) = t.req("POST", "/hub/shots", Some(&t.kitchen), Some(json!({"id": id, "source": "paddle", "ended": "manual", "duration_ds": 280}).to_string())).await;
    assert_eq!(s, 201);
    assert!(serde_json::from_slice::<Value>(&b).unwrap().get("samples_ignored").is_none());

    let samples: Vec<[i64; 2]> = (0..=280).map(|t| [t, if t < 40 { 0 } else { (t - 40) * 3 / 2 }]).collect();
    let (s, b) = t.req("PATCH", &format!("/hub/shots/{id}"), Some(&t.kitchen), Some(json!({"samples": samples, "samples_total": 290}).to_string())).await;
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!((s, &v["samples_ignored"]), (200, &json!(false)), "{v}");

    let c = t.pull.curve(&id).await.unwrap().unwrap();
    assert_eq!((c.n, c.samples_total, c.algo), (281, 290, pull_domain::curve::ALGO));
    assert_eq!(c.first_drops_ds, Some(47));
    assert_eq!(c.mean_flow, Some(1.5));

    // Garbage: the shot stays, the curve stays as it was.
    let (s, b) = t.req("PATCH", &format!("/hub/shots/{id}"), Some(&t.kitchen), Some(json!({"samples": [[5, 0], [3, "x"]]}).to_string())).await;
    assert_eq!((s, serde_json::from_slice::<Value>(&b).unwrap()["samples_ignored"].clone()), (200, json!(true)));
    assert_eq!(t.pull.curve(&id).await.unwrap().unwrap().n, 281);

    // On the POST, with a broken curve: the shot is saved anyway.
    let id2 = pull_domain::new_id();
    let (s, b) = t.req("POST", "/hub/shots", Some(&t.kitchen), Some(json!({"id": id2, "source": "hub", "ended": "auto", "duration_ds": 250, "samples": "nope"}).to_string())).await;
    assert_eq!((s, serde_json::from_slice::<Value>(&b).unwrap()["samples_ignored"].clone()), (201, json!(true)));
    assert!(t.pull.shot(&id2).await.is_ok());

    // The app reads it.
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (s, b) = t.req("GET", &format!("/api/v1/shots/{id}/curve"), Some(&phone), None).await;
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!((s, v["samples_received"].as_i64(), v["samples_total"].as_i64()), (200, Some(281), Some(290)));
    assert_eq!(v["samples"][100], json!([100, 90]));
    assert_eq!(t.req("GET", &format!("/api/v1/shots/{id2}/curve"), Some(&phone), None).await.0, 404);
}

/// The hub's own `Op::SetCurve` request is what the server stores, and the
/// answer maps to `Ack` in the hub's queue.
#[tokio::test]
async fn the_hubs_curve_op_is_stored() {
    let t = setup().await;
    let (id, create) = shot(None, Some(1795150000), StoppedBy::Paddle);
    assert_eq!(t.op(&t.kitchen, &create).await.0, 201);
    let samples: Vec<(u16, i16)> = (0..=250u16).map(|t| (t, if t < 50 { -1 } else { ((t - 50) * 2) as i16 })).collect();
    let op = Op::SetCurve { id: id.clone(), curve: pull_core::curve::CurveData { samples, total: 255 } };
    let (s, v) = t.op(&t.kitchen, &op).await;
    assert_eq!(api::outcome(Some(s)), Outcome::Ack);
    assert_eq!(v["samples_ignored"], json!(false), "{v}");
    let c = t.pull.curve(id.as_str()).await.unwrap().unwrap();
    assert_eq!((c.n, c.samples_total, c.mean_flow), (251, 255, Some(2.0)));
}

/// pull-hub's Python curve cases, as written there: the same body on both
/// backends gives the same answer and the same numbers.
#[tokio::test]
async fn the_python_suites_curve_cases() {
    let t = setup().await;
    let (id, op) = shot(None, None, StoppedBy::Stopper); // duration_ds 286
    t.op(&t.kitchen, &op).await;
    let p = format!("/hub/shots/{}", id.as_str());
    let patch = |body: Value| {
        let t = &t;
        let p = p.clone();
        async move {
            let (s, b) = t.req("PATCH", &p, Some(&t.kitchen), Some(body.to_string())).await;
            (s, serde_json::from_slice::<Value>(&b).unwrap())
        }
    };
    // w = 2 * (t - 40) dg: 1 g at t = 45, 2 g/s throughout.
    let samples: Vec<[i64; 2]> = (1..280).map(|t| [t, (t - 40).max(0) * 2]).collect();
    let (s, v) = patch(json!({"samples": samples, "samples_total": 281})).await;
    assert_eq!((s, &v["samples_ignored"]), (200, &json!(false)), "{v}");
    // A repeat replaces it (the hub retries after a lost answer).
    assert_eq!(patch(json!({"samples": samples, "samples_total": 281})).await.0, 200);
    let c = t.pull.curve(id.as_str()).await.unwrap().unwrap();
    assert_eq!((c.n, c.samples_total), (279, 281));
    assert_eq!((c.first_drops_ds, c.mean_flow, c.peak_flow, c.end_flow), (Some(45), Some(2.0), Some(2.0), Some(2.0)));

    // A PATCH without samples has no field.
    let (_, v) = patch(json!({"yield_dg": 360})).await;
    assert!(v.get("samples_ignored").is_none(), "{v}");

    // No curve in it (under 2 usable samples): ignored. Odd samples are
    // dropped, never the curve (diverges from PocketBase on purpose).
    let too_late = json!([[0, 0], [286 + 101, 0]]); // past duration_ds + 10 s
    for bad in [json!([]), json!([[1, 0]]), json!([[1, 2, 3], [2, 0]]), json!([[1, "x"], [2, 0]]), json!("nope"), too_late, json!([[1, 0], [2, 20001]])] {
        let (s, v) = patch(json!({"samples": bad})).await;
        assert_eq!((s, &v["samples_ignored"]), (200, &json!(true)), "{bad}");
    }
    assert_eq!(t.pull.curve(id.as_str()).await.unwrap().unwrap().n, 279, "a bad curve never replaces a good one");

    // Repaired: one wild weight and one sample past the stop dropped, and a
    // total below the count taken as the count.
    let mut odd = samples.clone();
    odd[100] = [101, 30000];
    odd.push([286 + 200, 0]);
    let (s, v) = patch(json!({"samples": odd, "samples_total": 5})).await;
    assert_eq!((s, &v["samples_ignored"]), (200, &json!(false)), "{v}");
    let c = t.pull.curve(id.as_str()).await.unwrap().unwrap();
    assert_eq!((c.n, c.samples_total, c.mean_flow), (278, 278, Some(2.0)));

    // On the POST, with a short curve.
    let id2 = pull_domain::new_id();
    let body = json!({"id": id2, "started_at": 1790000000, "duration_ds": 286, "yield_dg": null, "target_g": 36, "bean_id": null,
                      "stopped_by": "stopper", "samples": [[0, 0], [10, 20]], "samples_total": 2});
    let (s, b) = t.req("POST", "/hub/shots", Some(&t.kitchen), Some(body.to_string())).await;
    assert_eq!((s, serde_json::from_slice::<Value>(&b).unwrap()["samples_ignored"].clone()), (201, json!(false)));
}

/// The pre-brewing a shot was pulled with (pull-hub d6404c9): stored as
/// sent, first drops counted after the pause, and older bodies still fine.
#[tokio::test]
async fn a_shot_keeps_its_pre_brew() {
    let t = setup().await;
    let (id, op) = shot(None, Some(1795150000), StoppedBy::Paddle);
    let Op::Create(rec) = op else { unreachable!() };
    let op = Op::Create(ShotRecord { pre_brew: Some(pull_core::queue::PreBrew { in_ds: 15, out_ds: 30 }), ..rec });
    let (s, _) = t.op(&t.kitchen, &op).await;
    assert_eq!(api::outcome(Some(s)), Outcome::Ack);
    let rec = t.pull.shot(id.as_str()).await.unwrap();
    assert_eq!((rec.pre_brew_in_ds, rec.pre_brew_out_ds), (Some(15), Some(30)));
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (_, b) = t.req("GET", &format!("/api/v1/shots/{}", id.as_str()), Some(&phone), None).await;
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["pre_brew"], json!({"in": 1.5, "out": 3.0}));

    // 1.2 g through while the pump ran, drops from 6 s: first drops after the
    // pause, the 1.2 g on its own.
    let samples: Vec<(u16, i16)> = (0..=250u16).map(|t| (t, match t { 0..=14 => 0, 15..=59 => 12, _ => (12 + (t - 60) * 2) as i16 })).collect();
    let (s, v) = t.op(&t.kitchen, &Op::SetCurve { id: id.clone(), curve: pull_core::curve::CurveData { samples, total: 251 } }).await;
    assert_eq!((s, v["samples_ignored"].clone()), (200, json!(false)));
    let c = t.pull.curve(id.as_str()).await.unwrap().unwrap();
    assert_eq!((c.first_drops_ds, c.prebrew_dg), (Some(65), Some(12)));

    // Without pre_brew (older firmware, pre-brewing off): as before.
    let (id2, op) = shot(None, None, StoppedBy::Paddle);
    assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    assert_eq!(t.pull.shot(id2.as_str()).await.unwrap().pre_brew(), None);
    // A broken pre_brew never costs the shot.
    let body = json!({ "id": pull_domain::new_id(), "duration_ds": 250, "source": "paddle", "ended": "manual", "pre_brew": {"in": "x"} });
    assert_eq!(t.req("POST", "/hub/shots", Some(&t.kitchen), Some(body.to_string())).await.0, 201);
}

/// Hub logs: "Get logs" shows in the state, an upload answers it, a crash
/// upload comes on its own; size, reason and secrets are checked.
#[tokio::test]
async fn hub_logs() {
    let t = setup().await;
    let post = |body: Vec<u8>, reason: &'static str| {
        let app = t.app.clone();
        let tok = t.kitchen.clone();
        async move {
            let req = Request::post("/hub/logs")
                .header("Authorization", format!("Bearer {tok}"))
                .header("Content-Type", "text/plain; charset=utf-8")
                .header("X-Pull-Reason", reason)
                .header("X-Pull-Build", "35")
                .header("X-Pull-Uptime-Ms", "123456")
                .body(Body::from(body))
                .unwrap();
            let res = app.oneshot(req).await.unwrap();
            let s = res.status().as_u16();
            let b = res.into_body().collect().await.unwrap().to_bytes();
            (s, serde_json::from_slice::<Value>(&b).unwrap_or(Value::Null))
        }
    };
    let state = |tok: String| {
        let app = t.app.clone();
        async move {
            let res = app.oneshot(Request::get("/hub/state").header("Authorization", format!("Bearer {tok}")).body(Body::empty()).unwrap()).await.unwrap();
            serde_json::from_slice::<Value>(&res.into_body().collect().await.unwrap().to_bytes()).unwrap()
        }
    };
    let s0 = state(t.kitchen.clone()).await;
    assert_eq!(s0["logs_wanted"], Value::Null);

    // "Get logs": in the state (and a new version), only for this hub.
    t.pull.want_hub_logs(&t.kitchen_id).await.unwrap();
    let s1 = state(t.kitchen.clone()).await;
    assert!(s1["logs_wanted"].as_i64().is_some());
    assert_ne!(s1["version"], s0["version"]);
    assert_eq!(state(t.office.clone()).await["logs_wanted"], Value::Null);

    // The answer clears it; the BLE token never lands in storage.
    let m = t.pull.create_machine(&pull_service::MachineInput { name: Some("Micra".into()), ble_token: Some(Some("A".repeat(64))), ..Default::default() }).await.unwrap();
    let text = format!("I (1234) ble: connecting\nW (1300) oops token={}\n", "A".repeat(64));
    let (s, v) = post(text.into_bytes(), "request").await;
    assert_eq!(s, 201, "{v}");
    let id = v["id"].as_str().unwrap().to_owned();
    assert_eq!(state(t.kitchen.clone()).await["logs_wanted"], Value::Null);
    let (log, stored) = t.pull.store().hub_log(&id).await.unwrap().unwrap();
    assert_eq!((log.reason.as_str(), log.build, log.uptime_ms), ("request", Some(35), Some(123456)));
    assert!(!stored.contains(&"A".repeat(64)) && stored.contains("<ble token removed>"));
    let _ = m;

    // A crash upload, on its own: shown as unseen until opened.
    let (s, v) = post(b"E (5) panic: stack overflow in ui\nbacktrace: 0x4200...".to_vec(), "crash").await;
    assert_eq!(s, 201);
    let crash = t.pull.store().unseen_crash(&t.kitchen_id).await.unwrap().unwrap();
    assert_eq!(crash.id, v["id"].as_str().unwrap());
    // Deleting an unopened crash upload clears the note and badge with it;
    // another hub's id deletes nothing.
    assert!(t.pull.store().delete_hub_log(&t.pull.store().hub_by_name("office").await.unwrap().id, &crash.id).await.unwrap().is_none());
    assert!(t.pull.store().delete_hub_log(&t.kitchen_id, &crash.id).await.unwrap().is_some());
    assert!(t.pull.store().unseen_crash(&t.kitchen_id).await.unwrap().is_none());

    // Refused: too big, unknown reason, no hub token.
    assert_eq!(post(vec![b'x'; 64 * 1024 + 1], "request").await.0, 413);
    assert_eq!(post(b"x".to_vec(), "soak test").await.0, 400, "a space");
    assert_eq!(post(b"x".to_vec(), "Soak").await.0, 400, "upper case");
    let (s, v) = post(b"soak run 3: 30 sessions".to_vec(), "soak").await;
    assert_eq!(s, 201, "{v}");
    assert_eq!(t.pull.store().hub_log(v["id"].as_str().unwrap()).await.unwrap().unwrap().0.reason, "soak");
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let req = Request::post("/hub/logs").header("Authorization", format!("Bearer {phone}")).header("X-Pull-Reason", "request").body(Body::from("x")).unwrap();
    assert_eq!(t.app.clone().oneshot(req).await.unwrap().status(), 401);

    // Kept: the last 20 per hub; and at most 30 uploads an hour from one hub.
    let mut statuses = Vec::new();
    for _ in 0..30 {
        statuses.push(post(b"x".to_vec(), "request").await.0);
    }
    assert_eq!(statuses.iter().filter(|s| **s == 201).count(), 27, "3 were stored above");
    assert_eq!(statuses.last(), Some(&429));
    assert_eq!(t.pull.store().hub_logs(&t.kitchen_id).await.unwrap().len(), 20);
}

/// Bench soak runs: a hub's shots in a time range go for good, with their
/// curves; other hubs, other times and the hub's logs stay.
#[tokio::test]
async fn deleting_a_hubs_shots_by_time() {
    let t = setup().await;
    let mut ids = Vec::new();
    for at in [1795100000, 1795100600, 1795101200, 1795200000] {
        let (id, op) = shot(None, Some(at), StoppedBy::Paddle);
        assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
        ids.push(id);
    }
    let samples: Vec<(u16, i16)> = (0..=100u16).map(|x| (x, (x * 2) as i16)).collect();
    t.op(&t.kitchen, &Op::SetCurve { id: ids[1].clone(), curve: pull_core::curve::CurveData { samples, total: 101 } }).await;
    let (other, op) = shot(None, Some(1795100300), StoppedBy::Paddle);
    assert_eq!(t.op(&t.office, &op).await.0, 201);
    t.pull.hub_upload_log(&t.pull.store().device(&t.kitchen_id).await.unwrap(), "request", None, None, b"bench log").await.unwrap();

    let (_, reader) = t.pull.store().create_api_key("Reader", "shots:read", None).await.unwrap();
    let (_, writer) = t.pull.store().create_api_key("Bench", "shots:write", None).await.unwrap();
    let path = format!("/api/v1/hubs/{}/shots?from=1795100000&to=1795101200", t.kitchen_id);
    assert_eq!(t.req("DELETE", &path, Some(&reader), None).await.0, 403);
    let (s, b) = t.req("DELETE", &path, Some(&writer), None).await;
    assert_eq!(s, 200);
    assert_eq!(serde_json::from_slice::<Value>(&b).unwrap()["deleted"], 3);
    for id in &ids[..3] {
        assert!(t.pull.shot(id.as_str()).await.is_err(), "gone");
    }
    assert!(t.pull.curve(ids[1].as_str()).await.unwrap().is_none(), "the curve went with it");
    assert!(t.pull.shot(ids[3].as_str()).await.is_ok(), "outside the range");
    assert!(t.pull.shot(other.as_str()).await.is_ok(), "another hub's shot in the range");
    assert_eq!(t.pull.store().hub_logs(&t.kitchen_id).await.unwrap().len(), 1, "logs stay");
    // The change feed tells apps.
    let feed = t.pull.changes_since(0, 100).await.unwrap().0;
    assert!(feed.iter().any(|c| c.entity_id == ids[0].as_str() && c.op == "delete"));
}

/// The boiler at the pull (pull-hub 94544be): stored and shown; an odd one
/// is dropped, never the shot; unknown fields never cost a shot either.
#[tokio::test]
async fn a_shot_keeps_its_boiler_reading() {
    let t = setup().await;
    let (id, op) = shot(None, Some(1795150000), StoppedBy::Paddle);
    let Op::Create(rec) = op else { unreachable!() };
    let op = Op::Create(ShotRecord { boiler: Some(pull_core::queue::BoilerTemp { current_dc: 925, target_dc: 930 }), ..rec });
    let (s, _) = t.op(&t.kitchen, &op).await;
    assert_eq!(api::outcome(Some(s)), Outcome::Ack);
    let rec = t.pull.shot(id.as_str()).await.unwrap();
    assert_eq!((rec.boiler_current_c, rec.boiler_target_c), (Some(92.5), Some(93.0)));
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (_, b) = t.req("GET", &format!("/api/v1/shots/{}", id.as_str()), Some(&phone), None).await;
    assert_eq!(serde_json::from_slice::<Value>(&b).unwrap()["boiler"], json!({"current": 92.5, "target": 93.0}));

    for (extra, want) in [(json!({"boiler": {"current": "hot"}}), None), (json!({"boiler": null}), None), (json!({"boiler": {"current": 91.0}, "future_field": [1, 2]}), Some(91.0))] {
        let sid = pull_domain::new_id();
        let mut body = json!({ "id": sid, "duration_ds": 250, "source": "paddle", "ended": "manual" });
        for (k, v) in extra.as_object().unwrap() {
            body[k] = v.clone();
        }
        assert_eq!(t.req("POST", "/hub/shots", Some(&t.kitchen), Some(body.to_string())).await.0, 201, "{body}");
        assert_eq!(t.pull.shot(&sid).await.unwrap().boiler_current_c, want, "{body}");
    }
}

/// Puck prep: the hub sends none; a shot copies the steps of the last shot,
/// whatever the bag, so a routine set once carries on everywhere.
#[tokio::test]
async fn puck_prep_carries_forward() {
    let t = setup().await;
    let a = t.bean("Forever", "Peru & Guatemala, blend", 36).await;
    let b = t.bean("Kigeyo", "Rwanda, washed", 38).await;
    let dist = t.pull.add_prep_tool("Distributor", "4", "").await.unwrap();
    let wdt = t.pull.add_prep_tool("WDT", "", "").await.unwrap();
    assert!(t.pull.add_prep_tool("wdt", "", "").await.is_err(), "names are unique, any case");

    let (first, op) = shot(Some(&a), Some(1790000000), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    assert!(t.pull.shot(first.as_str()).await.unwrap().prep().is_empty());
    // WDT, then the distributor at its usual setting (an empty setting).
    let steps = vec![PrepEntry { tool: wdt.id.clone(), setting: String::new() }, PrepEntry { tool: dist.id.clone(), setting: String::new() }];
    let s = t.pull.edit_shot(first.as_str(), &BrewEdit { prep: Some(steps), ..Default::default() }, None).await.unwrap();
    assert_eq!(pull_store::prep_label(&s.prep()), "WDT · Distributor 4");

    // The next shot of the bag, and a shot of another bag, copy it.
    let (second, op) = shot(Some(&a), Some(1790003600), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    assert_eq!(pull_store::prep_label(&t.pull.shot(second.as_str()).await.unwrap().prep()), "WDT · Distributor 4");
    let (other, op) = shot(Some(&b), Some(1790007200), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    assert_eq!(pull_store::prep_label(&t.pull.shot(other.as_str()).await.unwrap().prep()), "WDT · Distributor 4");

    // A new setting on the latest shot (bag B) is what bag A's next shot gets:
    // the routine, not the bean.
    t.pull.edit_shot(other.as_str(), &BrewEdit { prep: Some(vec![PrepEntry { tool: dist.id.clone(), setting: "5".into() }]), ..Default::default() }, None).await.unwrap();
    let (third, op) = shot(Some(&a), Some(1790010800), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let third_shot = t.pull.shot(third.as_str()).await.unwrap();
    assert_eq!(pull_store::prep_label(&third_shot.prep()), "Distributor 5");

    // Renaming shows everywhere; the shot keeps its own setting.
    t.pull.edit_prep_tool(&dist.id, "Cera+", "6", "").await.unwrap();
    assert_eq!(pull_store::prep_label(&t.pull.shot(third.as_str()).await.unwrap().prep()), "Cera+ 5");
    // A used tool is archived, not deleted; an unknown tool is refused.
    assert!(t.pull.delete_prep_tool(&dist.id).await.is_err());
    assert!(t.pull.edit_shot(third.as_str(), &BrewEdit { prep: Some(vec![PrepEntry { tool: "nope".into(), setting: String::new() }]), ..Default::default() }, None).await.is_err());
    // An empty list clears it, and that carries forward too.
    t.pull.edit_shot(third.as_str(), &BrewEdit { prep: Some(vec![]), ..Default::default() }, None).await.unwrap();
    let (fourth, op) = shot(Some(&a), Some(1790014400), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    assert!(t.pull.shot(fourth.as_str()).await.unwrap().prep().is_empty());

    // The API: shots carry it, PATCH sets it.
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (st, body) = t.req("GET", &format!("/api/v1/shots/{}", other.as_str()), Some(&phone), None).await;
    assert_eq!(st, 200);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["prep"], json!([{ "tool_id": dist.id, "name": "Cera+", "setting": "5" }]));
    let patch = json!({ "prep": [{ "tool_id": wdt.id }, { "tool_id": dist.id, "setting": "7" }] }).to_string();
    let (st, body) = t.req("PATCH", &format!("/api/v1/shots/{}", fourth.as_str()), Some(&phone), Some(patch)).await;
    assert_eq!(st, 200);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["prep"][1], json!({ "tool_id": dist.id, "name": "Cera+", "setting": "7" }));
    let (st, body) = t.req("GET", "/api/v1/prep-tools", Some(&phone), None).await;
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((st, v["prep_tools"].as_array().map(Vec::len)), (200, Some(2)));
}

/// Roast degree: the hub gets the roast date, the degree and the espresso
/// window in days (it counts days in its own zone); none without a degree.
#[tokio::test]
async fn the_state_carries_the_rest_window() {
    let t = setup().await;
    let light = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let plain = t.bean("Santa Bárbara", "Colombia, washed", 34).await;
    t.pull
        .update_bean(&light, &BeanInput { roast_date: Some(Some("2026-11-20".into())), roast_level: Some(Some("light".into())), ..Default::default() }, None)
        .await
        .unwrap();
    assert!(t.pull.update_bean(&plain, &BeanInput { roast_level: Some(Some("blonde".into())), ..Default::default() }, None).await.is_err());
    let (s, body) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    assert_eq!(s, 200);
    let v: Value = serde_json::from_slice(&body).unwrap();
    let bean = |id: &str| v["beans"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap().clone();
    assert_eq!(bean(&light)["roast_level"], "light");
    assert_eq!(bean(&light)["roast_date"], "2026-11-20");
    assert_eq!(bean(&light)["rest_days"], json!([10, 21]));
    assert_eq!(bean(&plain)["rest_days"], Value::Null);
    // Settings change a level's window; a bag's own window wins, even
    // without a level; clearing it goes back to the level's.
    let mut w = pull_domain::roast::Windows::default();
    w.set("light", (12, 28));
    t.pull.set_rest_windows(&w).await.unwrap();
    t.pull.update_bean(&plain, &BeanInput { rest_window: Some(Some((5, 9))), ..Default::default() }, None).await.unwrap();
    assert!(t.pull.update_bean(&plain, &BeanInput { rest_window: Some(Some((9, 5))), ..Default::default() }, None).await.is_err());
    let (_, body) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    let v: Value = serde_json::from_slice(&body).unwrap();
    let bean = |id: &str| v["beans"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap().clone();
    assert_eq!(bean(&light)["rest_days"], json!([12, 28]));
    assert_eq!(bean(&plain)["rest_days"], json!([5, 9]));
    t.pull.update_bean(&light, &BeanInput { rest_window: Some(Some((9, 20))), ..Default::default() }, None).await.unwrap();
    t.pull.update_bean(&light, &BeanInput { rest_window: Some(None), ..Default::default() }, None).await.unwrap();
    assert_eq!(t.pull.bean(&light).await.unwrap().rest_window.map(|w| (w.from, w.to, w.own)), Some((12, 28, false)));
    // The firmware's own parser still reads the state.
    assert_eq!(t.state(&t.kitchen).await.beans.len(), 2);
}

/// A bag in the freezer stays off the hub and can't be picked; once thawed
/// it comes back with its window moved on by the days it was frozen.
#[tokio::test]
async fn frozen_bags_stay_off_the_hub() {
    let t = setup().await;
    let bag = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let other = t.bean("Santa Bárbara", "Colombia, washed", 34).await;
    let frozen = |thawed: Option<&str>| BeanInput {
        roast_date: Some(Some("2026-11-01".into())),
        roast_level: Some(Some("light".into())),
        freeze: Some(Some(("2026-11-05".into(), thawed.map(str::to_owned)))),
        ..Default::default()
    };
    t.pull.update_bean(&bag, &frozen(None), None).await.unwrap();
    let ids = |v: &Value| v["beans"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let (_, body) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    assert_eq!(ids(&serde_json::from_slice(&body).unwrap()), [other]);
    assert!(t.pull.pick(&t.kitchen_id, Some(&bag), None).await.is_err());
    // Thawed before it was frozen: refused.
    assert!(t.pull.update_bean(&bag, &frozen(Some("2026-11-04")), None).await.is_err());
    // Ten days in the freezer: the light window 10–21 becomes 20–31.
    t.pull.update_bean(&bag, &frozen(Some("2026-11-15")), None).await.unwrap();
    let (_, body) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    let v: Value = serde_json::from_slice(&body).unwrap();
    let b = v["beans"].as_array().unwrap().iter().find(|b| b["id"] == bag.as_str()).unwrap().clone();
    assert_eq!(b["rest_days"], json!([20, 31]));
    assert!(t.pull.pick(&t.kitchen_id, Some(&bag), None).await.is_ok());
    // Clearing it.
    t.pull.update_bean(&bag, &BeanInput { freeze: Some(None), ..Default::default() }, None).await.unwrap();
    let row = t.pull.bean(&bag).await.unwrap().row;
    assert_eq!((row.frozen_on, row.thawed_on), (None, None));
    assert_eq!(t.state(&t.kitchen).await.beans.len(), 2);
}

/// `last_shot_ds`: the bag's latest shot duration, any source, deleted ones
/// skipped; null for a bag without shots.
#[tokio::test]
async fn the_state_carries_the_last_shot_duration() {
    let t = setup().await;
    let bag = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let empty = t.bean("Santa Bárbara", "Colombia, washed", 34).await;
    let last = |v: &Value, id: &str| v["beans"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap()["last_shot_ds"].clone();
    let state = || async {
        let (s, body) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
        assert_eq!(s, 200);
        serde_json::from_slice::<Value>(&body).unwrap()
    };
    assert_eq!(last(&state().await, &bag), Value::Null);
    // Two hub shots: the later one counts.
    let mut ids = Vec::new();
    for (at, ds) in [(1790000000, 270), (1790003600, 305)] {
        let (id, mut op) = shot(Some(&bag), Some(at), StoppedBy::Stopper);
        if let Op::Create(r) = &mut op {
            r.duration_ds = ds;
        }
        assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
        ids.push(id);
    }
    assert_eq!(last(&state().await, &bag), json!(305));
    assert_eq!(last(&state().await, &empty), Value::Null);
    // A deleted shot no longer counts.
    t.pull.delete_shot(ids[1].as_str(), false, None).await.unwrap();
    assert_eq!(last(&state().await, &bag), json!(270));
    // The firmware's parser still reads the state.
    assert_eq!(t.state(&t.kitchen).await.beans.len(), 2);
}

/// Machine care: the hub reports cleaning runs (`POST /hub/care`, idempotent
/// per id) and reads when a backflush is due in `machine.care`.
#[tokio::test]
async fn care_is_logged_and_due_is_counted() {
    let t = setup().await;
    let m = t.pull.create_machine(&pull_service::MachineInput { name: Some("Micra".into()), model: Some("Linea Micra".into()), serial: Some(String::new()), ble_token: None, ..Default::default() }).await.unwrap();
    let bag = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let care = |v: &Value| v["machine"]["care"].clone();
    let state = || async {
        let (s, body) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
        assert_eq!(s, 200);
        serde_json::from_slice::<Value>(&body).unwrap()
    };
    // New machines count in shots: backflush every 20, detergent every 60.
    let c = care(&state().await);
    assert_eq!(c["backflush"], json!({ "due": false, "unit": "shots", "since": 0, "left": 20, "every": 20, "last_at": null }));
    assert_eq!(c["detergent"]["left"], 60);
    // 21 shots make the backflush due.
    let now = pull_service::now();
    for i in 0..21 {
        let (_, op) = shot(Some(&bag), Some(now + 1 + i), StoppedBy::Stopper);
        assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    }
    let c = care(&state().await);
    assert_eq!((c["backflush"]["due"].clone(), c["backflush"]["since"].clone(), c["backflush"]["left"].clone()), (json!(true), json!(21), json!(0)));
    assert_eq!(c["detergent"]["left"], 39);
    // The hub reports a water backflush: the count starts again; again is 200.
    let id = pull_domain::new_id();
    let body = json!({ "id": id, "kind": "backflush", "at": now + 30, "cycles": 5, "duration_s": 50 }).to_string();
    assert_eq!(t.req("POST", "/hub/care", Some(&t.kitchen), Some(body.clone())).await.0, 201);
    assert_eq!(t.req("POST", "/hub/care", Some(&t.kitchen), Some(body)).await.0, 200);
    let c = care(&state().await);
    assert_eq!((c["backflush"]["due"].clone(), c["backflush"]["since"].clone()), (json!(false), json!(0)));
    assert_eq!(c["backflush"]["last_at"], json!(now + 30));
    assert_eq!(c["detergent"]["since"], 21, "water doesn't reset detergent");
    // A detergent run resets both; a flush neither.
    let det = json!({ "id": pull_domain::new_id(), "kind": "detergent", "at": now + 40 }).to_string();
    assert_eq!(t.req("POST", "/hub/care", Some(&t.kitchen), Some(det)).await.0, 201);
    let flush = json!({ "id": pull_domain::new_id(), "kind": "flush" }).to_string();
    assert_eq!(t.req("POST", "/hub/care", Some(&t.kitchen), Some(flush)).await.0, 201);
    let c = care(&state().await);
    assert_eq!((c["backflush"]["last_at"].clone(), c["detergent"]["last_at"].clone()), (json!(now + 40), json!(now + 40)));
    // Bad kinds are refused; a kind without an interval is left out.
    let bad = json!({ "id": pull_domain::new_id(), "kind": "descale" }).to_string();
    assert_eq!(t.req("POST", "/hub/care", Some(&t.kitchen), Some(bad)).await.0, 400);
    t.pull.set_care_settings(&m.id, "days", Some(7), None).await.unwrap();
    let c = care(&state().await);
    assert_eq!(c["backflush"]["unit"], "days");
    assert!(c.get("detergent").is_none());
    // The firmware's parser still reads the state.
    assert!(t.state(&t.kitchen).await.machine.is_some());
}

/// Puck prep has no cap: a shot takes as many steps as the owner likes.
#[tokio::test]
async fn puck_prep_takes_any_number_of_steps() {
    let t = setup().await;
    let bag = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let wdt = t.pull.add_prep_tool("WDT", "", "").await.unwrap();
    let (id, op) = shot(Some(&bag), Some(1790000000), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let steps: Vec<PrepEntry> = (0..15).map(|i| PrepEntry { tool: wdt.id.clone(), setting: i.to_string() }).collect();
    let s = t.pull.edit_shot(id.as_str(), &BrewEdit { prep: Some(steps), ..Default::default() }, None).await.unwrap();
    assert_eq!(s.prep().len(), 15);
    assert_eq!(s.prep()[14].setting, "14");
}

/// Grinders: a new shot takes the last shot's grinder (else the default);
/// the grind is filled only from earlier shots on the same grinder.
#[tokio::test]
async fn shots_take_a_grinder_and_its_grind() {
    let t = setup().await;
    let bag = t.bean("Gatomboya", "Kenya, washed", 36).await;
    let sense = t.pull.add_grinder("Fiorenzato AllGround Sense", "", None).await.unwrap();
    let hand = t.pull.add_grinder("Hand grinder", "", None).await.unwrap();
    assert!(t.pull.add_grinder("hand grinder", "", None).await.is_err(), "names are unique, any case");
    t.pull.set_default_grinder(&sense.id, true, None).await.unwrap();

    // No earlier shot: the default grinder.
    let (first, op) = shot(Some(&bag), Some(1790000000), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let s = t.pull.shot(first.as_str()).await.unwrap();
    assert_eq!(s.grinder_id.as_deref(), Some(sense.id.as_str()));
    t.pull.edit_shot(first.as_str(), &BrewEdit { grind: Some("12".into()), ..Default::default() }, None).await.unwrap();

    // Next shot: same grinder, its grind.
    let (second, op) = shot(Some(&bag), Some(1790003600), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let s = t.pull.shot(second.as_str()).await.unwrap();
    assert_eq!((s.grinder_id.as_deref(), s.grind.as_str()), (Some(sense.id.as_str()), "12"));

    // Moving it to the hand grinder: no grind from the other grinder.
    let s = t.pull.edit_shot(second.as_str(), &BrewEdit { grinder_id: Some(Some(hand.id.clone())), ..Default::default() }, None).await.unwrap();
    assert_eq!((s.grinder_name.as_deref(), s.grind.as_str()), (Some("Hand grinder"), ""));
    t.pull.edit_shot(second.as_str(), &BrewEdit { grind: Some("1.4".into()), ..Default::default() }, None).await.unwrap();

    // The next shot follows the last shot's grinder (hand) and its grind there.
    let (third, op) = shot(Some(&bag), Some(1790007200), StoppedBy::Stopper);
    t.op(&t.kitchen, &op).await;
    let s = t.pull.shot(third.as_str()).await.unwrap();
    assert_eq!((s.grinder_id.as_deref(), s.grind.as_str()), (Some(hand.id.as_str()), "1.4"));
    // Back to the Sense: its own last grind comes back; a typed grind stays.
    let s = t.pull.edit_shot(third.as_str(), &BrewEdit { grinder_id: Some(Some(sense.id.clone())), ..Default::default() }, None).await.unwrap();
    assert_eq!(s.grind, "12");

    // The API: shots carry the grinder, PATCH sets it, grinders are listed;
    // a used grinder can't be deleted, only archived.
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (st, body) = t.req("GET", &format!("/api/v1/shots/{}", third.as_str()), Some(&phone), None).await;
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((st, v["grinder"]["name"].clone()), (200, json!("Fiorenzato AllGround Sense")));
    let patch = json!({ "grinder_id": null }).to_string();
    let (st, body) = t.req("PATCH", &format!("/api/v1/shots/{}", third.as_str()), Some(&phone), Some(patch)).await;
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((st, v["grinder"].clone()), (200, Value::Null));
    let (st, body) = t.req("GET", "/api/v1/grinders", Some(&phone), None).await;
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!((st, v["grinders"].as_array().map(Vec::len)), (200, Some(2)));
    assert!(t.pull.delete_grinder(&sense.id, None).await.is_err());
    t.pull.archive_grinder(&sense.id, true, None).await.unwrap();
    assert!(!t.pull.grinder(&sense.id).await.unwrap().default_for_new, "archiving drops the default");
}

/// A body that breaks off mid-transfer (the hub went to sleep) is refused
/// before any handler, and still answered as JSON with the reason.
#[tokio::test]
async fn a_cut_off_body_gets_a_json_400() {
    let t = setup().await;
    let chunks: Vec<Result<bytes::Bytes, std::io::Error>> =
        vec![Ok(bytes::Bytes::from(vec![b'x'; 100])), Err(std::io::Error::new(std::io::ErrorKind::ConnectionReset, "connection reset"))];
    let req = Request::builder()
        .method("POST")
        .uri("/hub/logs")
        .header("Authorization", format!("Bearer {}", t.kitchen))
        .header("X-Pull-Reason", "request")
        .header("Content-Length", "6244")
        .body(Body::from_stream(futures_util::stream::iter(chunks)))
        .unwrap();
    let res = t.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.headers()["content-type"], "application/json");
    let v: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(v["error"], "bad_request");
    assert!(v["message"].as_str().unwrap().contains("Failed to buffer the request body"), "{v}");
    // Our own refusals keep their JSON as it was.
    let (s, b) = t.req("POST", "/hub/logs", Some(&t.kitchen), Some("x".into())).await;
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!((s, v["error"].as_str()), (400, Some("validation")), "{v}");
}

#[tokio::test]
async fn state_origin_falls_back_to_country_and_process() {
    let t = setup().await;
    let id = t
        .pull
        .create_bean(&BeanInput { name: Some("Kigeyo".into()), country: Some("Rwanda".into()), processing: Some("Washed".into()), decaffeinated: Some(true), ..Default::default() }, None)
        .await
        .unwrap()
        .row
        .id;
    let own = t.bean("Forever", "Peru & Guatemala, blend", 36).await;
    let st = t.state(&t.kitchen).await;
    let origin = |id: &str| st.beans.iter().find(|b| b.id == id).unwrap().origin.clone();
    assert_eq!(origin(&id), "Rwanda, Washed");
    assert_eq!(origin(&own), "Peru & Guatemala, blend");
    let (_, raw) = t.req("GET", "/hub/state", Some(&t.kitchen), None).await;
    let v: Value = serde_json::from_slice(&raw).unwrap();
    let decaf = v["beans"].as_array().unwrap().iter().find(|b| b["id"] == id.as_str()).unwrap()["decaffeinated"].clone();
    assert_eq!(decaf, true);
}

/// Machines on shots (17 Dec): a hub's shots take its machine, a hand shot
/// the last shot's (else the only one); an archived machine is offered for
/// none, and one with shots is archived, not deleted.
#[tokio::test]
async fn shots_say_which_machine_made_them() {
    let t = setup().await;
    let input = |n: &str| pull_service::MachineInput { name: Some(n.into()), ..Default::default() };
    let micra = t.pull.create_machine(&input("Micra")).await.unwrap();
    let bag = t.bean("Gatomboya", "Kenya, washed", 36).await;
    // One machine: the hub's shot (no pick) is made on it.
    let (_, op) = shot(Some(&bag), Some(pull_service::now() - 100), StoppedBy::Stopper);
    assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    let first = t.pull.shots(&pull_store::ShotQuery { bean_id: None, before: None, limit: 1 }).await.unwrap().remove(0);
    assert_eq!(first.machine_id.as_deref(), Some(micra.id.as_str()));
    // A second machine, assigned to the hub: its shots take it.
    let mini = t.pull.create_machine(&input("Mini")).await.unwrap();
    t.pull.set_hub_machine(&t.kitchen_id, Some(&mini.id)).await.unwrap();
    let (_, op) = shot(Some(&bag), Some(pull_service::now() - 50), StoppedBy::Stopper);
    assert_eq!(t.op(&t.kitchen, &op).await.0, 201);
    let second = t.pull.shots(&pull_store::ShotQuery { bean_id: None, before: None, limit: 1 }).await.unwrap().remove(0);
    assert_eq!(second.machine_id.as_deref(), Some(mini.id.as_str()));
    // Typed in without a machine: the last shot's; with one: that one.
    let hand = |m: Option<&str>| pull_service::HandShot { bean_id: Some(bag.clone()), started_at: pull_service::now() - 10, duration_ds: 280, yield_dg: None, dose_dg: None, grind: None, rating: None, note: String::new(), machine_id: m.map(str::to_owned), boiler: None };
    assert_eq!(t.pull.add_shot_by_hand(hand(None)).await.unwrap().machine_id.as_deref(), Some(mini.id.as_str()));
    assert_eq!(t.pull.add_shot_by_hand(hand(Some(&micra.id))).await.unwrap().machine_id.as_deref(), Some(micra.id.as_str()));
    // The API shows it, and an edit can change or clear it.
    let (_, phone) = t.pull.create_device(pull_service::DeviceKind::Phone, "Phone").await.unwrap();
    let (s, body) = t.req("GET", &format!("/api/v1/shots/{}", second.id), Some(&phone), None).await;
    assert_eq!(s, 200);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["machine"], json!({ "id": mini.id, "name": "Mini" }));
    let e = t.pull.edit_shot(&second.id, &pull_store::BrewEdit { machine_id: Some(None), ..Default::default() }, None).await.unwrap();
    assert_eq!(e.machine_id, None);
    // Shots made on it: archive, not delete; the count says why.
    let err = t.pull.delete_machine(&micra.id).await.unwrap_err().to_string();
    assert!(err.contains("archive it instead"), "{err}");
    let archived = t.pull.update_machine(&micra.id, &pull_service::MachineInput { archived: Some(true), ..Default::default() }).await.unwrap();
    assert!(archived.archived_at.is_some());
    assert_eq!(archived.shots, 2);
    // A machine nobody used goes.
    let spare = t.pull.create_machine(&input("Spare")).await.unwrap();
    t.pull.delete_machine(&spare.id).await.unwrap();
}
