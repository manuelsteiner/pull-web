//! The La Marzocco login of a machine, on its own page in the settings slot.

use topcoat::{
    Result,
    context::Cx,
    router::{page, query_params},
    view::{View, view},
};

use super::{here, machine_id};
use crate::{
    app::Msg,
    ui::{guard, icon, notices, password_input, pull},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let id = machine_id(cx)?.clone();
    let Ok(m) = pull(cx).machine(&id).await else {
        return Err(topcoat::router::error::not_found().into());
    };
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(here(&id))>icon(name: "back") (&m.name)</a>
            <div class="page-head"><h1>"La Marzocco login"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"The login of the La Marzocco app. This server keeps it to talk to La Marzocco for the hub and the app, and never shows the password again."</p>
            <form class="form" method="post" action=(format!("{}/lm-login", here(&id))) autocomplete="off">
                <section class="card form">
                    <div class="field-row two">
                        <div class="field"><label for="lm-user2">"La Marzocco email"</label><input id="lm-user2" name="username" type="email" required="" value=(m.lm_username.clone().unwrap_or_default()) spellcheck="false"></div>
                        <div class="field"><label for="lm-pass2">"Password"</label>password_input(id: "lm-pass2", name: "password", autocomplete: "new-password", min: None)</div>
                    </div>
                </section>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "link") "Connect"</button>
                    <a class="pill" href=(here(&id))>icon(name: "close") "Cancel"</a>
                </div>
            </form>
        </main>
    })
}
