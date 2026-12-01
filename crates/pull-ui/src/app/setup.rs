//! First start: choose the owner's username and password. Only while no
//! owner exists.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, href, page, query_params, route},
    view::{View, view},
};

use crate::{app::{Msg, login::signin_head}, ui::{back, icon, notices, password_input, pull, user_error}};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    if pull(cx).owner_exists().await? {
        return Err(see_other("/login").into());
    }
    let msg = query_params::<Msg>(cx)?.clone();
    Ok(view! {
        <main id="main">
            <div class="signin">
                signin_head()
                <form class="form" method="post" action=(href!(create))>
                    <p class="secondary" style="text-align:center">"First start: choose how you sign in."</p>
                    notices(saved: None, error: msg.error.clone())
                    <div class="field">
                        <label for="username">"Username"</label>
                        <input id="username" name="username" autocomplete="username" required="" autofocus="">
                    </div>
                    <div class="field">
                        <label for="password">"Password"</label>
                        password_input(id: "password", name: "password", autocomplete: "new-password", min: Some(8))
                        <span class="help">"At least 8 characters. Passkeys and Pocket ID come later."</span>
                    </div>
                    <button class="pill main" type="submit">icon(name: "next") "Continue"</button>
                </form>
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct SetupForm {
    username: String,
    password: String,
}

#[route(POST)]
pub async fn create(cx: &Cx, Form(f): Form<SetupForm>) -> Result<SeeOther> {
    let p = pull(cx);
    if p.owner_exists().await? {
        return Ok(see_other("/login"));
    }
    match p.set_owner(&f.username, &f.password).await {
        Ok(()) => Ok(see_other("/login")),
        Err(e) => Ok(back("/setup", "error", &user_error(e)?)),
    }
}
