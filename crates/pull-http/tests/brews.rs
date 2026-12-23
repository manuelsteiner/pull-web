//! Filter brews next to espresso: `/brews`, `/brewers`, `/recipes`, and the
//! espresso surfaces (`/shots`, bean shot fields, `/stats`, `/hub/state`)
//! that must not change for the app before brews.

use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use pull_service::{DeviceKind, Pull};
use pull_store::{BeanInput, Store};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn setup() -> (Router, Pull, String) {
    let store = Store::memory().await.unwrap();
    let pull = Pull::new(store, pull_media::Files::new(std::env::temp_dir().join(format!("pull-brew-test-{}", pull_domain::new_id()))));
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

/// A pour over: bloom 0–5 s to 45 g, wait, pour 30–60 s to 250 g, drain.
fn pour_over() -> Vec<[i64; 2]> {
    let mut v = Vec::new();
    for t in (0..=2000).step_by(2) {
        let w = match t {
            0..=50 => t * 9,
            51..=300 => 450,
            301..=600 => 450 + (t - 300) * 2050 / 300,
            _ => 2500,
        };
        v.push([t, w]);
    }
    v
}

#[tokio::test]
async fn a_filter_brew_stays_out_of_the_espresso_surfaces() {
    let (app, pull, t) = setup().await;
    let t = t.as_str();
    let bean = pull.create_bean(&BeanInput { name: Some("Kochere".into()), ..Default::default() }, None).await.unwrap();
    let bean_id = bean.row.id.clone();

    // One shot as the shipped app saves it.
    let shot = pull_domain::new_id();
    let (s, r) = call(
        &app,
        "POST",
        "/api/v1/shots",
        t,
        Some(json!({"id": shot, "bean_id": bean_id, "source": "phone", "ended": "auto", "duration_ds": 290, "started_at": pull_service::now() - 3600, "dose_dg": 180, "grind": "2.4"})),
    )
    .await;
    assert_eq!(s, 201, "{r}");
    let before_bean = call(&app, "GET", &format!("/api/v1/beans/{bean_id}"), t, None).await.1;

    // A brewer, a recipe, and a filter brew from the phone with its curve.
    let (s, w) = call(&app, "POST", "/api/v1/brewers", t, Some(json!({"name": "Origami", "method": "pourover"}))).await;
    assert_eq!(s, 201, "{w}");
    let brewer = w["id"].as_str().unwrap().to_owned();
    let (s, r) =
        call(&app, "POST", "/api/v1/recipes", t, Some(json!({"name": "One pour", "method": "pourover", "dose_dg": 150, "water_dg": 2500, "text": "0:00 to 45 g, bloom\n0:30 to 250 g\nSwirl once."})))
            .await;
    assert_eq!(s, 201, "{r}");
    assert_eq!(r["cues"].as_array().unwrap().len(), 2);
    let recipe = r["id"].as_str().unwrap().to_owned();

    let brew = pull_domain::new_id();
    let samples = pour_over();
    let (s, b) = call(
        &app,
        "POST",
        "/api/v1/brews",
        t,
        Some(json!({"id": brew, "source": "phone", "bean_id": bean_id, "brewer_id": brewer, "recipe_id": recipe, "duration_ds": 2000, "started_at": pull_service::now() - 600, "dose_dg": 150, "water_dg": 2500, "grind": "18", "samples": samples, "samples_total": samples.len(), "marks": [[1500, "drawdown"]]})),
    )
    .await;
    assert_eq!(s, 201, "{b}");
    assert_eq!(b["mode"], "brew");
    assert_eq!(b["method"], "pourover");
    assert_eq!(b["ratio"], 16.67);
    assert_eq!(b["recipe"]["name"], "One pour");
    assert!(b["recipe_text"].as_str().unwrap().starts_with("0:00"));
    assert_eq!(b["samples_ignored"], false);
    // A retry is not a second brew.
    let (s, again) = call(&app, "POST", "/api/v1/brews", t, Some(json!({"id": brew, "source": "phone", "duration_ds": 2000}))).await;
    assert_eq!(s, 200, "{again}");
    // A shot's id is not a filter brew's.
    assert_eq!(call(&app, "POST", "/api/v1/brews", t, Some(json!({"id": shot, "source": "phone", "brewer_id": brewer, "duration_ds": 2000}))).await.0, 409);

    // The espresso surfaces are as before.
    let (_, shots) = call(&app, "GET", "/api/v1/shots", t, None).await;
    assert_eq!(shots["shots"].as_array().unwrap().iter().map(|s| s["id"].clone()).collect::<Vec<_>>(), vec![json!(shot)]);
    assert_eq!(call(&app, "GET", &format!("/api/v1/shots/{brew}"), t, None).await.0, 404);
    assert_eq!(call(&app, "PATCH", &format!("/api/v1/shots/{brew}"), t, Some(json!({"rating": 4}))).await.0, 404);
    assert_eq!(call(&app, "POST", &format!("/api/v1/shots/{brew}/delete"), t, None).await.0, 404);
    let after_bean = call(&app, "GET", &format!("/api/v1/beans/{bean_id}"), t, None).await.1;
    for k in ["shots", "last_pulled_at", "last_grind", "last_shot_ds"] {
        assert_eq!(after_bean[k], before_bean[k], "{k}");
    }
    assert_eq!(after_bean["brews"], 1);
    assert!(after_bean["last_brewed_at"].as_i64().is_some());
    assert_eq!(before_bean["last_brew"], Value::Null);
    assert_eq!((after_bean["last_brew"]["id"].clone(), after_bean["last_brew"]["brewer"].clone()), (json!(brew), json!("Origami")));
    let (_, stats) = call(&app, "GET", "/api/v1/stats", t, None).await;
    assert_eq!(stats["summary"]["shots"], 1);
    assert_eq!(stats["filter"]["summary"]["brews"], 1);
    assert_eq!(stats["filter"]["brewers"][0]["name"], "Origami");
    assert_eq!(stats["filter"]["hours"].as_array().unwrap().iter().filter_map(|h| h.as_i64()).sum::<i64>(), 1);
    assert_eq!(stats["filter"]["periods"].as_array().unwrap().iter().filter_map(|p| p["brews"].as_i64()).sum::<i64>(), 1);
    assert_eq!(stats["filter"]["beans"][0]["id"], json!(bean_id));

    // The brew lists.
    let ids = |v: &Value| v["brews"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(ids(&call(&app, "GET", "/api/v1/brews", t, None).await.1), vec![brew.clone(), shot.clone()]);
    assert_eq!(ids(&call(&app, "GET", "/api/v1/brews?mode=brew", t, None).await.1), vec![brew.clone()]);
    assert_eq!(ids(&call(&app, "GET", "/api/v1/brews?mode=pull", t, None).await.1), vec![shot.clone()]);
    assert_eq!(ids(&call(&app, "GET", &format!("/api/v1/brews?brewer_id={brewer}"), t, None).await.1), vec![brew.clone()]);
    assert_eq!(call(&app, "GET", "/api/v1/brews?mode=tea", t, None).await.0, 400);

    // The curve says what happened.
    let (s, c) = call(&app, "GET", &format!("/api/v1/brews/{brew}/curve"), t, None).await;
    assert_eq!(s, 200, "{c}");
    assert_eq!(c["pours"].as_array().unwrap().len(), 2, "{c}");
    assert_eq!(c["marks"], json!([[1500, "drawdown"]]));
    assert!(c["bloom"]["s"].as_i64().is_some(), "{c}");

    // Edits; a shot isn't edited here.
    let (s, e) = call(&app, "PATCH", &format!("/api/v1/brews/{brew}"), t, Some(json!({"rating": 5, "water_temp_c": 94, "note": "sweet"}))).await;
    assert_eq!(s, 200, "{e}");
    assert_eq!(e["rating"], 5);
    assert_eq!(e["water_temp_c"], 94.0);
    assert_eq!(call(&app, "PATCH", &format!("/api/v1/brews/{shot}"), t, Some(json!({"rating": 5}))).await.0, 404);

    // The carry-over for the next brew with this brewer.
    let (_, d) = call(&app, "GET", &format!("/api/v1/brews/defaults?brewer_id={brewer}&bean_id={bean_id}"), t, None).await;
    assert_eq!(d["dose_dg"], 150);
    assert_eq!(d["water_dg"], 2500);
    assert_eq!(d["grind"], "18");
    assert_eq!(d["recipe_id"], json!(recipe));

    // A used brewer can't be deleted, only archived.
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/brewers/{brewer}"), t, None).await.0, 409);
    let (_, w) = call(&app, "PATCH", &format!("/api/v1/brewers/{brewer}"), t, Some(json!({"archived": true}))).await;
    assert!(w["archived_at"].as_i64().is_some());

    // Delete and restore.
    assert_eq!(call(&app, "POST", &format!("/api/v1/brews/{brew}/delete"), t, None).await.0, 204);
    assert_eq!(ids(&call(&app, "GET", "/api/v1/brews?mode=brew", t, None).await.1), Vec::<String>::new());
    assert_eq!(call(&app, "POST", &format!("/api/v1/brews/{brew}/restore"), t, None).await.0, 200);

    // The next shot still takes its grinder and grind from the last shot.
    let next = pull_domain::new_id();
    call(&app, "POST", "/api/v1/shots", t, Some(json!({"id": next, "bean_id": bean_id, "source": "phone", "ended": "auto", "duration_ds": 300}))).await;
    assert_eq!(call(&app, "GET", &format!("/api/v1/shots/{next}"), t, None).await.1["grind"], "2.4");
}

#[tokio::test]
async fn filter_beans_stay_off_the_hub() {
    let (_, pull, _) = setup().await;
    let (hub, token) = pull.create_hub("kitchen", 0, "").await.unwrap();
    let _ = hub;
    let app = pull_http::router(pull.clone());
    for (name, kind) in [("Espresso bag", Some("espresso")), ("Omni bag", Some("omni")), ("Filter bag", Some("filter")), ("Plain bag", None)] {
        pull.create_bean(&BeanInput { name: Some(name.into()), roasting_type: kind.map(|k| Some(k.to_owned())), ..Default::default() }, None).await.unwrap();
    }
    let req = Request::builder().uri("/hub/state").header("Authorization", format!("Bearer {token}")).body(Body::empty()).unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status().as_u16(), 200);
    let v: Value = serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let mut names: Vec<String> = v["beans"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap().to_owned()).collect();
    names.sort();
    assert_eq!(names, ["Espresso bag", "Omni bag", "Plain bag"]);
}

#[tokio::test]
async fn recipes_and_prep_modes() {
    let (app, _, t) = setup().await;
    let t = t.as_str();
    assert_eq!(call(&app, "POST", "/api/v1/recipes", t, Some(json!({"name": "Shot", "method": "espresso"}))).await.0, 400);
    assert_eq!(call(&app, "POST", "/api/v1/brewers", t, Some(json!({"name": "Linea", "method": "espresso"}))).await.0, 400);
    let (_, r) = call(&app, "POST", "/api/v1/recipes", t, Some(json!({"name": "Inverted", "method": "aeropress", "text": "Stir."}))).await;
    let id = r["id"].as_str().unwrap();
    let (_, r) = call(&app, "PATCH", &format!("/api/v1/recipes/{id}"), t, Some(json!({"text": "1:30 press"}))).await;
    assert_eq!(r["cues"][0]["at_s"], 90);
    assert_eq!(r["name"], "Inverted");
    assert_eq!(call(&app, "DELETE", &format!("/api/v1/recipes/{id}"), t, None).await.0, 204);

    let (s, p) = call(&app, "POST", "/api/v1/prep-tools", t, Some(json!({"name": "Hario paper", "mode": "filter"}))).await;
    assert_eq!(s, 201, "{p}");
    assert_eq!(p["mode"], "filter");
    call(&app, "POST", "/api/v1/prep-tools", t, Some(json!({"name": "WDT"}))).await;
    let names = |v: Value| v["prep_tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(names(call(&app, "GET", "/api/v1/prep-tools", t, None).await.1).len(), 2);
    assert_eq!(names(call(&app, "GET", "/api/v1/prep-tools?mode=espresso", t, None).await.1), ["WDT"]);
    assert_eq!(names(call(&app, "GET", "/api/v1/prep-tools?mode=filter", t, None).await.1), ["Hario paper"]);
}

/// Brewers, machines and prep tools carry a drawing: by name, or chosen.
#[tokio::test]
async fn pictures_follow_the_name_until_one_is_chosen() {
    let (app, _, t) = setup().await;
    let t = t.as_str();
    let (s, all) = call(&app, "GET", "/api/v1/pictures", t, None).await;
    assert_eq!(s, 200);
    assert!(all["pictures"].as_array().unwrap().iter().any(|p| p["key"] == "chemex" && p["kind"] == "brewer" && p["label"] == "Chemex"));

    let (_, w) = call(&app, "POST", "/api/v1/brewers", t, Some(json!({"name": "Orea Z1 MK2", "method": "pourover"}))).await;
    assert_eq!((&w["picture"], &w["picture_shown"]), (&Value::Null, &json!("orea-z1")));
    let path = format!("/api/v1/brewers/{}", w["id"].as_str().unwrap());
    let (_, w) = call(&app, "PATCH", &path, t, Some(json!({"picture": "chemex"}))).await;
    assert_eq!((&w["picture"], &w["picture_shown"], &w["name"]), (&json!("chemex"), &json!("chemex"), &json!("Orea Z1 MK2")));
    assert_eq!(call(&app, "PATCH", &path, t, Some(json!({"picture": "wdt"}))).await.0, 400, "a prep tool's drawing");
    let (_, w) = call(&app, "PATCH", &path, t, Some(json!({"name": "Origami"}))).await;
    assert_eq!(w["picture"], "chemex", "left alone when not sent");
    let (_, w) = call(&app, "PATCH", &path, t, Some(json!({"picture": null}))).await;
    assert_eq!((&w["picture"], &w["picture_shown"]), (&Value::Null, &json!("origami")));

    let (s, _) = call(&app, "POST", "/api/v1/prep-tools", t, Some(json!({"name": "Nope", "picture": "chemex"}))).await;
    assert_eq!(s, 400);
    let (_, p) = call(&app, "POST", "/api/v1/prep-tools", t, Some(json!({"name": "Nope", "picture": "brush"}))).await;
    assert_eq!(p["picture_shown"], "brush", "a refused one left nothing behind");

    for (path, name, auto, other) in [("grinders", "Fiorenzato AllGround Sense", "allground", "niche"), ("kettles", "Hario Buono", "buono", "stagg-ekg")] {
        let (_, g) = call(&app, "POST", &format!("/api/v1/{path}"), t, Some(json!({"name": name}))).await;
        assert_eq!((&g["picture"], &g["picture_shown"]), (&Value::Null, &json!(auto)));
        let (_, g) = call(&app, "PATCH", &format!("/api/v1/{path}/{}", g["id"].as_str().unwrap()), t, Some(json!({"picture": other}))).await;
        assert_eq!((&g["picture_shown"], &g["name"]), (&json!(other), &json!(name)));
    }

    let (_, m) = call(&app, "POST", "/api/v1/machines", t, Some(json!({"name": "Micra", "model": "Linea Micra"}))).await;
    assert_eq!(m["picture_shown"], "linea-micra");
    let (_, m) = call(&app, "PATCH", &format!("/api/v1/machines/{}", m["id"].as_str().unwrap()), t, Some(json!({"picture": "e61"}))).await;
    assert_eq!((&m["picture_shown"], &m["model"]), (&json!("e61"), &json!("Linea Micra")));

    // Before it's saved: the same answer as the saved record's.
    for (q, key) in [
        ("kind=grinder&name=Niche%20Zero", "niche"),
        ("kind=grinder&name=", "grinder"),
        ("kind=brewer&name=Mine&method=aeropress", "aeropress"),
        ("kind=brewer&name=Orea%20Z1%20MK2&method=pourover", "orea-z1"),
        ("kind=machine&name=Kitchen&model=Linea%20Micra", "linea-micra"),
        ("kind=kettle&name=Hario%20Buono&type=stagg_ekg_pro", "stagg-ekg"),
        ("kind=kettle&name=Hario%20Buono&type=", "buono"),
        ("kind=prep&name=Mine&note=puck%20screen", "puck-screen"),
    ] {
        let (s, m) = call(&app, "GET", &format!("/api/v1/pictures/match?{q}"), t, None).await;
        assert_eq!((s, &m["key"]), (200, &json!(key)), "{q}");
        assert!(m["label"].is_string(), "{q}");
    }
    let (s, _) = call(&app, "GET", "/api/v1/pictures/match?kind=spoon", t, None).await;
    assert_eq!(s, 400);
}
