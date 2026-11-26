//! Passkey ceremonies, called by `pull.js`: add one (signed in, from
//! Settings), sign in with one, remove one.

use pull_service::webauthn::{PublicKeyCredential, RegisterPublicKeyCredential};
use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{content::{Form, Json}, error::SeeOther, route},
};

use crate::ui::{back, base_url, begin_session, guard, pull, safe_next, session_hash, user_error};

fn problem(e: pull_service::Error) -> Result<Json<Value>> {
    let msg = match e {
        pull_service::Error::Unauthorized => "That passkey didn't work.".to_owned(),
        e => user_error(e)?,
    };
    Ok(Json(json!({"error": msg})))
}

#[route(POST "./register-start")]
pub async fn register_start(cx: &Cx) -> Result<Json<Value>> {
    guard(cx).await?;
    let key = session_hash(cx).await?.unwrap_or_default();
    match pull(cx).passkey_register_start(&base_url(cx), &key).await {
        Ok(ccr) => Ok(Json(json!({"options": ccr}))),
        Err(e) => problem(e),
    }
}

#[derive(Deserialize)]
pub struct RegisterFinish {
    name: String,
    credential: RegisterPublicKeyCredential,
}

#[route(POST "./register-finish")]
pub async fn register_finish(cx: &Cx, Json(f): Json<RegisterFinish>) -> Result<Json<Value>> {
    guard(cx).await?;
    let key = session_hash(cx).await?.unwrap_or_default();
    match pull(cx).passkey_register_finish(&base_url(cx), &key, &f.name, &f.credential).await {
        Ok(()) => Ok(Json(json!({"to": "/settings?saved=Passkey%20added"}))),
        Err(e) => problem(e),
    }
}

#[route(POST "./login-start")]
pub async fn login_start(cx: &Cx) -> Result<Json<Value>> {
    match pull(cx).passkey_login_start(&base_url(cx)).await {
        Ok((id, rcr)) => Ok(Json(json!({"id": id, "options": rcr}))),
        Err(e) => problem(e),
    }
}

#[derive(Deserialize)]
pub struct LoginFinish {
    id: String,
    credential: PublicKeyCredential,
    next: Option<String>,
}

#[route(POST "./login-finish")]
pub async fn login_finish(cx: &Cx, Json(f): Json<LoginFinish>) -> Result<Json<Value>> {
    if let Err(e) = pull(cx).passkey_login_finish(&base_url(cx), &f.id, &f.credential).await {
        return problem(e);
    }
    begin_session(cx, "passkey").await?;
    Ok(Json(json!({"to": safe_next(f.next.as_deref()).unwrap_or_else(|| "/".into())})))
}

#[derive(Deserialize)]
pub struct DeleteForm {
    id: String,
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<DeleteForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).delete_passkey(&f.id).await {
        Ok(()) => Ok(back("/settings", "saved", "Passkey removed")),
        Err(e) => Ok(back("/settings", "error", &user_error(e)?)),
    }
}
