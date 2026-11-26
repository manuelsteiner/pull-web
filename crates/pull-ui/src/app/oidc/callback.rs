//! `/oidc/callback`: back from the provider. Register this URL at the
//! provider (Settings shows it).

use pull_service::OidcOutcome;
use topcoat::{
    Result,
    context::Cx,
    router::{error::see_other, page, query_params},
    view::{View, view},
};

use crate::ui::{back, base_url, begin_session, pull, user_error};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
    pub error_description: Option<String>,
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let q = query_params::<CallbackQuery>(cx)?.clone();
    let (Some(code), Some(state)) = (q.code.as_deref(), q.state.as_deref()) else {
        let why = q.error_description.or(q.error).unwrap_or_else(|| "The provider sent no code.".into());
        return Err(back("/login", "error", &format!("Sign-in cancelled: {why}")).into());
    };
    let to = match pull(cx).oidc_finish(&base_url(cx), code, state).await {
        Ok(OidcOutcome::SignIn { next }) => {
            begin_session(cx, "oidc").await?;
            see_other(next.unwrap_or_else(|| "/".into()))
        }
        Ok(OidcOutcome::Linked { name }) => back("/settings", "saved", &format!("Linked {name}")),
        Err(e) => back("/login", "error", &user_error(e)?),
    };
    // Pages redirect by returning the redirect as their error.
    let go: Result<()> = Err(to.into());
    go?;
    Ok(view! { "" })
}
