//! One hub: name, time zone, next bean, token.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, module_param, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::{Msg, settings::TokenQuery},
    ui::{back, guard, icon, notices, pull, seen, stash_token, take_token, token_card, user_error, zone_select},
};

module_param!(pub hub_id: String else bad_request);

fn here(id: &str) -> String {
    format!("/settings/hubs/{id}")
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = hub_id(cx)?.clone();
    let h = match p.store().hub(&id).await {
        Ok(h) => h,
        Err(_) => return Err(topcoat::router::error::not_found().into()),
    };
    let beans = p.beans(Some(false)).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let token = query_params::<TokenQuery>(cx)?.clone().token.and_then(|k| take_token(&k));
    let online = p.hub_online(&id);
    let zone = if h.tz_name.is_empty() { pull_domain::zone::guess(&h.tz).unwrap_or("Europe/Vienna").to_owned() } else { h.tz_name.clone() };
    let (seen_text, seen_dot) = seen(h.last_seen_at);
    let machines = p.machines().await?;
    let machine = p.hub_machine(h.machine_id.as_deref()).await?;
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>(&h.name)</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some((_, t)) = &token {
                token_card(label: h.name.clone(), token: t.clone(), hint: "Shown once. Enter it with this server's address on the hub's setup page.")
            }
            <section class="card rows">
                <div class="r"><span class="l">"Status"</span><span>if !seen_dot.is_empty() { <span class=(seen_dot)></span> } (&seen_text) if online { " · listening" }</span></div>
                <div class="r"><span class="l">"Firmware"</span><span>(h.version.clone().unwrap_or_else(|| "–".into()))</span></div>
                <div class="r"><span class="l">"Machine"</span>
                    if let Some(m) = &machine {
                        <a href=(format!("/settings/machines/{}", m.id))>(&m.name) if m.ble_token.is_none() { " · no token" }</a>
                    } else if machines.is_empty() {
                        <a href="/settings">"None yet"</a>
                    } else {
                        <span>"Pick one below"</span>
                    }
                </div>
            </section>
            if machines.len() >= 2 {
                <section class="card">
                    <div class="section-head"><h2>"Machine"</h2></div>
                    <p class="secondary">"The machine this hub talks to. It gets that machine's BLE token."</p>
                    <form method="post" action=(format!("{}/machine", here(&id))) class="form">
                        <label class="visually-hidden" for="machine">"Machine"</label>
                        <select class="pick" id="machine" name="machine_id" data-autosubmit="">
                            <option value="">"None"</option>
                            for m in &machines {
                                <option value=(&m.id) selected=(h.machine_id.as_deref() == Some(m.id.as_str())) data-secondary=(m.model.clone())>(&m.name)</option>
                            }
                        </select>
                        <noscript><button class="pill small" type="submit">"Save"</button></noscript>
                    </form>
                </section>
            }
            <section class="card">
                <div class="section-head"><h2>"Next bean"</h2></div>
                <p class="secondary">"Shared with the hub: whichever picks last wins."</p>
                <form method="post" action=(format!("{}/pick", here(&id))) class="form">
                    <label class="visually-hidden" for="pick">"Next bean"</label>
                    <select class="pick" id="pick" name="bean_id" data-autosubmit="" data-search="Search beans">
                        <option value="">"None"</option>
                        for b in &beans {
                            <option value=(&b.row.id) selected=(h.pick_bean_id.as_deref() == Some(b.row.id.as_str())) data-secondary=(format!("{} g", b.row.target_g))>(&b.row.name)</option>
                        }
                    </select>
                    if h.pick_bean_id.is_some() {
                        <span class="help">if h.pick_seen_at.is_some() { <span class="green">"The hub has it."</span> } else { "The hub hasn't fetched it yet." }</span>
                    }
                    <noscript><button class="pill small" type="submit">"Pick"</button></noscript>
                </form>
            </section>
            <section class="card">
                <div class="section-head"><h2>"Name and time zone"</h2></div>
                <form method="post" action=(format!("{}/edit", here(&id))) class="form">
                    <div class="field">
                        <label for="name">"Name"</label>
                        <input id="name" name="name" required="" maxlength="60" value=(&h.name)>
                    </div>
                    <div class="field">
                        <label for="zone">"Time zone"</label>
                        zone_select(id: "zone", name: "zone", selected: zone)
                        <span class="help">"The hub follows summer time on its own."</span>
                    </div>
                    <div class="actions"><button class="pill main" type="submit">"Save"</button></div>
                </form>
            </section>
            <section class="card">
                <div class="section-head"><h2>"Token"</h2></div>
                <p class="secondary">"A new token replaces the old one; the hub needs it entered again."</p>
                <div class="actions">
                    <form method="post" action=(format!("{}/token", here(&id))) data-confirm="Replace this hub's token?">
                        <button class="pill small" type="submit">icon(name: "key") "New token"</button>
                    </form>
                    <form method="post" action=(format!("{}/remove", here(&id))) data-confirm=(format!("Remove {}? Its shots stay.", h.name))>
                        <button class="pill small" type="submit">icon(name: "trash") "Remove hub"</button>
                    </form>
                </div>
            </section>
        </main>
    })
}

#[derive(Deserialize)]
pub struct PickForm {
    #[serde(default)]
    bean_id: String,
}

#[route(POST "./pick")]
pub async fn pick(cx: &Cx, Form(f): Form<PickForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    let bean = (!f.bean_id.is_empty()).then_some(f.bean_id.as_str());
    match pull(cx).pick(&id, bean, None).await {
        Ok(_) => Ok(back(&here(&id), "saved", "Picked")),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct MachineForm {
    #[serde(default)]
    machine_id: String,
}

#[route(POST "./machine")]
pub async fn set_machine(cx: &Cx, Form(f): Form<MachineForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    let m = (!f.machine_id.is_empty()).then_some(f.machine_id.as_str());
    match pull(cx).set_hub_machine(&id, m).await {
        Ok(()) => Ok(back(&here(&id), "saved", "Saved")),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct EditForm {
    name: String,
    zone: String,
}

#[route(POST "./edit")]
pub async fn edit(cx: &Cx, Form(f): Form<EditForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    let p = pull(cx);
    if let Err(e) = p.rename_device(&id, &f.name).await {
        return Ok(back(&here(&id), "error", &user_error(e)?));
    }
    match p.set_hub_zone(&id, &f.zone).await {
        Ok(()) => Ok(back(&here(&id), "saved", "Saved")),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}

#[route(POST "./token")]
pub async fn new_token(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    let t = pull(cx).rotate_token(&id).await?;
    Ok(see_other(format!("{}?token={}", here(&id), stash_token("hub", t))))
}

#[route(POST "./remove")]
pub async fn remove(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).revoke_device(hub_id(cx)?).await?;
    Ok(back("/settings", "saved", "Hub removed"))
}
