//! Add or replace a machine's BLE token, on its own page in the settings slot.

use topcoat::{
    Result,
    context::Cx,
    router::{page, query_params},
    view::{View, view},
};

use super::{here, machine_id};
use crate::{
    app::Msg,
    ui::{ble_token_input, guard, icon, notices, pull},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let id = machine_id(cx)?.clone();
    let Ok(m) = pull(cx).machine(&id).await else {
        return Err(topcoat::router::error::not_found().into());
    };
    let has_token = m.ble_token.is_some();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(here(&id))>icon(name: "back") (&m.name)</a>
            <div class="page-head"><h1>(if has_token { "Replace BLE token" } else { "Add BLE token" })</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <form class="form" method="post" action=(format!("{}/token", here(&id)))>
                <section class="card form">
                    <div class="field">
                        <label for="ble_token">(if has_token { "New token" } else { "Token" })</label>
                        ble_token_input(id: "ble_token", required: true)
                        <span class="help">"Paste the 64 characters. It isn't shown again; the hub picks it up within seconds."</span>
                    </div>
                </section>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "check") "Save token"</button>
                    <a class="pill" href=(here(&id))>icon(name: "close") "Cancel"</a>
                </div>
            </form>
        </main>
    })
}
