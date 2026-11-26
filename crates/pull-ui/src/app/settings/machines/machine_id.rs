//! One machine: name, model, serial, and its BLE token (set or replaced
//! here, never shown back).

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, module_param, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, ble_token_input, date_label, guard, icon, notices, pull, user_error},
};

module_param!(pub machine_id: String else bad_request);

fn here(id: &str) -> String {
    format!("/settings/machines/{id}")
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = machine_id(cx)?.clone();
    let m = match p.machine(&id).await {
        Ok(m) => m,
        Err(_) => return Err(topcoat::router::error::not_found().into()),
    };
    let msg = query_params::<Msg>(cx)?.clone();
    let tz = p.local_tz().await;
    let all = p.machines().await?;
    let hubs: Vec<String> = p
        .hubs()
        .await?
        .into_iter()
        .filter(|h| h.machine_id.as_deref() == Some(id.as_str()) || (h.machine_id.is_none() && all.len() == 1))
        .map(|h| h.name)
        .collect();
    let has_token = m.ble_token.is_some();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>(&m.name)</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <section class="card rows">
                <div class="r"><span class="l">"Model"</span><span>(if m.model.is_empty() { "–" } else { &m.model })</span></div>
                <div class="r"><span class="l">"Serial"</span><span>(if m.serial.is_empty() { "–" } else { &m.serial })</span></div>
                <div class="r"><span class="l">"BLE token"</span>
                    <span>
                        if let Some(at) = m.token_set_at.filter(|_| has_token) { <span class="dot green"></span> "Set " (date_label(&tz, at)) } else { <span class="dot amber"></span> "Not set" }
                    </span>
                </div>
                <div class="r"><span class="l">"Hubs"</span><span>(if hubs.is_empty() { "None".to_owned() } else { hubs.join(", ") })</span></div>
            </section>

            <section class="card">
                <div class="section-head"><h2>icon(name: "key") "BLE token"</h2></div>
                <p class="secondary">"The hub and the PULL app use it to talk to the machine. Get it with Apollo 2's lmtoken; it only changes when the machine is paired again."</p>
                <details class="add" open=(!has_token)>
                    <summary class="pill small">icon(name: if has_token { "edit" } else { "plus" }) (if has_token { "Replace token" } else { "Add token" })</summary>
                    <form class="form" method="post" action=(format!("{}/token", here(&id)))>
                        <div class="field">
                            <label for="ble_token">(if has_token { "New token" } else { "Token" })</label>
                            ble_token_input(id: "ble_token", required: true)
                            <span class="help">"Paste the 64 characters. It isn't shown again; the hub picks it up within seconds."</span>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">"Save token"</button></div>
                    </form>
                </details>
                if has_token {
                    <form method="post" action=(format!("{}/clear-token", here(&id))) class="signout" data-confirm="Remove the token? The hub and the app can't talk to the machine until it's added again.">
                        <button class="pill small" type="submit">"Remove token"</button>
                    </form>
                }
            </section>

            <section class="card">
                <div class="section-head"><h2>"Details"</h2></div>
                <form method="post" action=(format!("{}/edit", here(&id))) class="form">
                    <div class="field-row two">
                        <div class="field">
                            <label for="name">"Name"</label>
                            <input id="name" name="name" required="" maxlength="60" value=(&m.name)>
                        </div>
                        <div class="field">
                            <label for="model">"Model"</label>
                            <input id="model" name="model" maxlength="60" value=(&m.model)>
                        </div>
                    </div>
                    <div class="field">
                        <label for="serial">"Serial number"</label>
                        <input id="serial" name="serial" maxlength="60" autocomplete="off" spellcheck="false" value=(&m.serial)>
                    </div>
                    <div class="actions"><button class="pill main" type="submit">"Save"</button></div>
                </form>
            </section>

            <div class="danger-row">
                <form method="post" action=(format!("{}/remove", here(&id))) data-confirm=(format!("Remove {} and its token?", m.name))>
                    <button class="pill small danger" type="submit">icon(name: "trash") "Remove machine"</button>
                </form>
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct TokenForm {
    #[serde(default)]
    ble_token: String,
}

#[route(POST "./token")]
pub async fn set_token(cx: &Cx, Form(f): Form<TokenForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let input = pull_service::MachineInput { ble_token: Some(Some(f.ble_token)), ..Default::default() };
    match pull(cx).update_machine(&id, &input).await {
        Ok(_) => Ok(back(&here(&id), "saved", "Token saved")),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}

#[route(POST "./clear-token")]
pub async fn clear_token(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let input = pull_service::MachineInput { ble_token: Some(None), ..Default::default() };
    pull(cx).update_machine(&id, &input).await?;
    Ok(back(&here(&id), "saved", "Token removed"))
}

#[derive(Deserialize)]
pub struct EditForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    serial: String,
}

#[route(POST "./edit")]
pub async fn edit(cx: &Cx, Form(f): Form<EditForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let input = pull_service::MachineInput { name: Some(f.name), model: Some(f.model), serial: Some(f.serial), ble_token: None };
    match pull(cx).update_machine(&id, &input).await {
        Ok(_) => Ok(back(&here(&id), "saved", "Saved")),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}

#[route(POST "./remove")]
pub async fn remove(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).delete_machine(machine_id(cx)?).await?;
    Ok(back("/settings", "saved", "Machine removed"))
}
