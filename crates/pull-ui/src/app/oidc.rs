//! Single sign-on (OIDC, e.g. Pocket ID): set up the provider, link an
//! identity, sign in. `/oidc/start` sends the browser to the provider;
//! `/oidc/callback` is where it comes back.

pub mod callback;
pub mod start;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, route},
};

use crate::ui::{back, guard, pull, user_error};

#[derive(Deserialize)]
pub struct ProviderForm {
    label: String,
    issuer: String,
    client_id: String,
    client_secret: Option<String>,
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<ProviderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    // An empty secret field keeps the stored secret.
    let secret = f.client_secret.as_deref().filter(|s| !s.is_empty());
    match pull(cx).set_oidc_config(&f.issuer, &f.client_id, secret, &f.label).await {
        Ok(()) => Ok(back("/settings", "saved", "Single sign-on saved. Link your account next.")),
        Err(e) => Ok(back("/settings", "error", &user_error(e)?)),
    }
}

#[route(POST "./remove")]
pub async fn remove(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).remove_oidc().await?;
    Ok(back("/settings", "saved", "Single sign-on removed"))
}

#[derive(Deserialize)]
pub struct UnlinkForm {
    issuer: String,
    subject: String,
}

#[route(POST "./unlink")]
pub async fn unlink(cx: &Cx, Form(f): Form<UnlinkForm>) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).unlink_oidc(&f.issuer, &f.subject).await?;
    Ok(back("/settings", "saved", "Account unlinked"))
}
