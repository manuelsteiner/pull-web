//! Sign in with username and password. Passkeys and OIDC come later.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, href, page, query_params, route},
    view::{View, view},
};

use crate::{app::Msg, ui::{back, icon, notices, password_input, pull, safe_next}};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct Next {
    pub next: Option<String>,
}

#[topcoat::view::component]
pub async fn signin_head(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <header>
            <svg class="drop big-drop" viewBox="0 0 64 72" aria-hidden="true">
                <path class="o" d=(crate::ui::DROP_OUTLINE)></path>
                <path class="c" d=(crate::ui::DROP_CREMA)></path>
            </svg>
            <span class="word">"PULL"</span>
        </header>
    })
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    if !pull(cx).owner_exists().await? {
        return Err(see_other("/setup").into());
    }
    let msg = query_params::<Msg>(cx)?.clone();
    let next = safe_next(query_params::<Next>(cx)?.next.as_deref());
    let sso = match pull(cx).oidc_config().await? {
        Some(o) if !pull(cx).oidc_identities().await?.is_empty() => Some(o.label),
        _ => None,
    };
    let sso_href = format!("/oidc/start{}", next.as_deref().map(|n| format!("?next={}", urlencoding::encode(n))).unwrap_or_default());
    let passkey = pull(cx).passkeys_possible(&crate::ui::base_url(cx)) && !pull(cx).passkeys().await?.is_empty();
    Ok(view! {
        <main id="main">
            <div class="signin">
                signin_head()
                <form class="form" method="post" action=(href!(login))>
                    notices(saved: None, error: msg.error.clone())
                    <div class="field">
                        <label for="username">"Username"</label>
                        <input id="username" name="username" autocomplete="username" required="" autofocus="">
                    </div>
                    <div class="field">
                        <label for="password">"Password"</label>
                        password_input(id: "password", name: "password", autocomplete: "current-password", min: None)
                    </div>
                    if let Some(n) = &next {
                        <input type="hidden" name="next" value=(n)>
                    }
                    <button class="pill main" type="submit">icon(name: "signin") "Sign in"</button>
                    if passkey || sso.is_some() {
                        <div class="or"><span>"or"</span></div>
                    }
                    if let Some(label) = &sso {
                        <a class="pill" href=(&sso_href)>icon(name: "link") "Sign in with " (label)</a>
                    }
                    if passkey {
                        <button class="pill" type="button" data-passkey-login=(next.clone().unwrap_or_else(|| "/".into()))>icon(name: "key") "Sign in with a passkey"</button>
                    }
                </form>
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct LoginForm {
    username: String,
    password: String,
    next: Option<String>,
}

#[route(POST)]
pub async fn login(cx: &Cx, Form(f): Form<LoginForm>) -> Result<SeeOther> {
    let p = pull(cx);
    if let Err(e) = p.check_password(&f.username, &f.password).await {
        let again = match safe_next(f.next.as_deref()) {
            Some(n) => format!("/login?next={}", urlencoding::encode(&n)),
            None => "/login".into(),
        };
        let why = match e {
            pull_service::Error::Conflict(m) => m,
            _ => "That username and password don't match.".into(),
        };
        return Ok(back(&again, "error", &why));
    }
    crate::ui::begin_session(cx, "password").await?;
    Ok(see_other(safe_next(f.next.as_deref()).unwrap_or_else(|| "/".into())))
}
