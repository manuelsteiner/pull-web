//! Sign in with username and password. Passkeys and OIDC come later.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, href, page, query_params, request::headers, route},
    session,
    view::{View, view},
};

use crate::{app::Msg, ui::{back, notices, pull}};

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
                        <input id="password" name="password" type="password" autocomplete="current-password" required="">
                    </div>
                    <button class="pill main" type="submit">"Sign in"</button>
                </form>
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct LoginForm {
    username: String,
    password: String,
}

#[route(POST)]
pub async fn login(cx: &Cx, Form(f): Form<LoginForm>) -> Result<SeeOther> {
    let p = pull(cx);
    if p.check_password(&f.username, &f.password).await.is_err() {
        return Ok(back("/login", "error", "That username and password don't match."));
    }
    let s = session::start(cx).await?;
    let expires = s.expires_at.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let ua = headers(cx).get("user-agent").and_then(|v| v.to_str().ok()).unwrap_or("").chars().take(200).collect::<String>();
    p.start_session(&hex::encode(*s.token_hash), expires, &ua).await?;
    Ok(see_other("/"))
}
