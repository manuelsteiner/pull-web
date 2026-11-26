//! `/oidc/start?next=…` (sign in) or `?link=1` (signed in: link an account).

use topcoat::{
    Result,
    context::Cx,
    router::{error::see_other, page, query_params},
    view::{View, view},
};

use crate::ui::{back, base_url, guard, pull, safe_next, user_error};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct StartQuery {
    pub next: Option<String>,
    pub link: Option<String>,
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let q = query_params::<StartQuery>(cx)?.clone();
    let link = q.link.is_some();
    if link {
        guard(cx).await?;
    }
    let from = if link { "/settings" } else { "/login" };
    let to = match pull(cx).oidc_start(&base_url(cx), safe_next(q.next.as_deref()), link).await {
        Ok(url) => see_other(url),
        Err(e) => back(from, "error", &user_error(e)?),
    };
    // Pages redirect by returning the redirect as their error.
    let go: Result<()> = Err(to.into());
    go?;
    Ok(view! { "" })
}
