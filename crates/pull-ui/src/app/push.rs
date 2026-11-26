//! Web Push on this browser: subscribe, unsubscribe, test (from Settings).

use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{content::{Form, Json}, error::SeeOther, route},
};

use crate::ui::{back, guard, pull, user_error};

#[derive(Deserialize)]
pub struct Keys {
    p256dh: String,
    auth: String,
}

#[derive(Deserialize)]
pub struct Subscribe {
    endpoint: String,
    keys: Keys,
    name: Option<String>,
}

#[route(POST "./key")]
pub async fn key(cx: &Cx) -> Result<Json<Value>> {
    guard(cx).await?;
    Ok(Json(json!({ "key": pull(cx).push_public_key().await? })))
}

#[route(POST "./subscribe")]
pub async fn subscribe(cx: &Cx, Json(s): Json<Subscribe>) -> Result<Json<Value>> {
    guard(cx).await?;
    let p = pull(cx);
    match p.push_subscribe(&s.endpoint, &s.keys.p256dh, &s.keys.auth, s.name.as_deref().unwrap_or("")).await {
        Ok(_) => {
            let _ = p.push_all(&pull_service::Notice { title: "Notifications are on".into(), body: "You'll hear about each shot the hub saves.".into(), url: "/shots".into(), tag: "hello".into() }).await;
            Ok(Json(json!({ "to": "/settings?saved=Notifications%20on" })))
        }
        Err(e) => Ok(Json(json!({ "error": user_error(e)? }))),
    }
}

#[derive(Deserialize)]
pub struct Endpoint {
    endpoint: String,
}

#[route(POST "./unsubscribe")]
pub async fn unsubscribe(cx: &Cx, Json(e): Json<Endpoint>) -> Result<Json<Value>> {
    guard(cx).await?;
    pull(cx).push_unsubscribe_endpoint(&e.endpoint).await?;
    Ok(Json(json!({ "to": "/settings?saved=Notifications%20off" })))
}

#[derive(Deserialize)]
pub struct IdForm {
    id: String,
}

#[route(POST "./remove")]
pub async fn remove(cx: &Cx, Form(f): Form<IdForm>) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).push_unsubscribe(&f.id).await?;
    Ok(back("/settings", "saved", "Removed"))
}

#[route(POST "./test")]
pub async fn test(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let n = pull_service::Notice { title: "36.2 g · Test".into(), body: "This is how a shot will look.".into(), url: "/shots".into(), tag: "test".into() };
    match pull(cx).push_all(&n).await {
        Ok(0) => Ok(back("/settings", "error", "No device took it. Turn notifications off and on again there.")),
        Ok(k) => Ok(back("/settings", "saved", &format!("Sent to {k} device{}", if k == 1 { "" } else { "s" }))),
        Err(e) => Ok(back("/settings", "error", &user_error(e)?)),
    }
}
