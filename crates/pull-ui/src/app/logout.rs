use topcoat::{Result, context::Cx, router::{error::{SeeOther, see_other}, route}, session};

use crate::ui::pull;

#[route(POST)]
pub async fn logout(cx: &Cx) -> Result<SeeOther> {
    if let Some(h) = session::stop(cx).await? {
        pull(cx).end_session(&hex::encode(*h)).await?;
    }
    Ok(see_other("/login"))
}
