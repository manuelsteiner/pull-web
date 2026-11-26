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
