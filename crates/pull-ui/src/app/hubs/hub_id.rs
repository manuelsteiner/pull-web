use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, module_param, route},
};

use crate::ui::{back, guard, pull, user_error};

module_param!(pub hub_id: String else bad_request);

#[derive(Deserialize)]
pub struct PickForm {
    #[serde(default)]
    bean_id: String,
}

#[route(POST "./pick")]
pub async fn pick(cx: &Cx, Form(f): Form<PickForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let bean = (!f.bean_id.is_empty()).then_some(f.bean_id.as_str());
    match pull(cx).pick(hub_id(cx)?, bean, None).await {
        Ok(_) => Ok(back("/hubs", "saved", "Picked")),
        Err(e) => Ok(back("/hubs", "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct TzForm {
    #[serde(default)]
    tz: String,
}

#[route(POST "./tz")]
pub async fn tz(cx: &Cx, Form(f): Form<TzForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let hub = p.store().hub(hub_id(cx)?).await.map_err(pull_service::Error::from)?;
    match p.set_hub_tz(&hub.name, f.tz.trim()).await {
        Ok(_) => Ok(back("/hubs", "saved", "Time zone saved")),
        Err(e) => Ok(back("/hubs", "error", &user_error(e)?)),
    }
}
