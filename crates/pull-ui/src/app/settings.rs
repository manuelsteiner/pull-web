//! Settings: account, time zone, hubs, phones and assistants.

pub mod hubs;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, guard, icon, notices, password_input, pull, seen, session_hash, stash_token, take_token, token_card, user_error, zone_select},
};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct TokenQuery {
    pub token: Option<String>,
}

fn device_icon(kind: &str) -> &'static str {
    match kind {
        "hub" => "hub",
        "phone" => "phone",
        _ => "agent",
    }
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let token = query_params::<TokenQuery>(cx)?.clone().token.and_then(|k| take_token(&k));
    let user = p.owner_name().await?;
    let zone = p.time_zone().await;
    let hubs = p.hubs().await?;
    let others: Vec<pull_service::Device> = p.devices().await?.into_iter().filter(|d| d.kind != "hub" && d.revoked_at.is_none()).collect();
    let online: Vec<bool> = hubs.iter().map(|h| p.hub_online(&h.id)).collect();
    let mcp_url = format!("{}/mcp", p.base_url(topcoat::router::request::headers(cx).get("host").and_then(|v| v.to_str().ok())));
    Ok(view! {
        <main id="main" class="narrow">
            <div class="page-head"><h1>"Settings"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some((label, t)) = &token {
                token_card(label: label.clone(), token: t.clone(), hint: "Shown once. Copy it now: only its hash is stored.")
            }

            <section class="card">
                <div class="section-head"><h2>"Hubs"</h2></div>
                if hubs.is_empty() { <p class="secondary">"No hubs yet."</p> }
                <ul class="list">
                    for (h, on) in hubs.iter().zip(online.iter()) {
                        <li>
                            <a href=(format!("/settings/hubs/{}", h.id))>
                                icon(name: "hub")
                                <span class="what"><span>(&h.name)</span>
                                    <span class="secondary">
                                        if !seen(h.last_seen_at).1.is_empty() { <span class=(seen(h.last_seen_at).1)></span> }
                                        (seen(h.last_seen_at).0)
                                        if *on { " · listening" }
                                        if !h.tz_name.is_empty() { " · " (pull_domain::zone::city(&h.tz_name)) }
                                    </span>
                                </span>
                                icon(name: "next")
                            </a>
                        </li>
                    }
                </ul>
                <details class="add">
                    <summary class="pill small">icon(name: "plus") "Add a hub"</summary>
                    <form class="form" method="post" action="/settings/add-hub">
                        <div class="field">
                            <label for="hub-name">"Name"</label>
                            <input id="hub-name" name="name" required="" maxlength="60" placeholder="Kitchen">
                        </div>
                        <div class="field">
                            <label for="hub-zone">"Time zone"</label>
                            zone_select(id: "hub-zone", name: "zone", selected: zone.clone())
                        </div>
                        <div class="actions"><button class="pill main" type="submit">"Add hub"</button></div>
                    </form>
                </details>
            </section>

            <section class="card">
                <div class="section-head"><h2>"Phones and assistants"</h2></div>
                <p class="secondary">"Apps and assistants use a token each. Revoke one to lock it out."</p>
                <div class="connect">
                    <span class="secondary">"To connect Claude or another assistant, add a custom connector with this URL. It signs in here."</span>
                    <div class="token" id="mcp-url">(&mcp_url)</div>
                    <button class="pill small" type="button" data-copy="mcp-url">icon(name: "copy") "Copy"</button>
                </div>
                <ul class="list">
                    for d in &others {
                        <li class="row">
                            icon(name: device_icon(&d.kind))
                            <span class="what"><span>(&d.name)</span><span class="secondary">(if d.kind == "phone" { "Phone" } else { "Assistant" }) " · " (seen(d.last_seen_at).0)</span></span>
                            <form method="post" action="/settings/revoke" data-confirm=(format!("Revoke {}? It can't sign in any more.", d.name))>
                                <input type="hidden" name="id" value=(&d.id)>
                                <button class="icon-btn" type="submit" aria-label=(format!("Revoke {}", d.name))>icon(name: "trash")</button>
                            </form>
                        </li>
                    }
                </ul>
                <details class="add">
                    <summary class="pill small">icon(name: "plus") "Add a token"</summary>
                    <form class="form" method="post" action="/settings/add-device">
                        <div class="field-row">
                            <div class="field">
                                <label for="dev-name">"Name"</label>
                                <input id="dev-name" name="name" required="" maxlength="60" placeholder="iPhone">
                            </div>
                            <div class="field">
                                <label for="dev-kind">"Kind"</label>
                                <select class="pick" id="dev-kind" name="kind">
                                    <option value="phone">"Phone"</option>
                                    <option value="agent">"Assistant (MCP)"</option>
                                </select>
                            </div>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">"Create token"</button></div>
                    </form>
                </details>
            </section>

            <section class="card">
                <div class="section-head"><h2>"Time zone"</h2></div>
                <p class="secondary">"For the dates and times on these pages."</p>
                <form class="form" method="post" action="/settings/zone" data-autosubmit-form="">
                    <div class="field">
                        <label class="visually-hidden" for="zone">"Time zone"</label>
                        zone_select(id: "zone", name: "zone", selected: zone.clone())
                    </div>
                    <noscript><button class="pill" type="submit">"Save"</button></noscript>
                </form>
            </section>

            <section class="card">
                <div class="section-head"><h2>"Account"</h2></div>
                <div class="rows"><div class="r"><span class="l">"Username"</span><span>(&user)</span></div></div>
                <details class="add">
                    <summary class="pill small">icon(name: "key") "Change password"</summary>
                    <form class="form" method="post" action="/settings/password">
                        <div class="field">
                            <label for="current">"Current password"</label>
                            password_input(id: "current", autocomplete: "current-password", min: None)
                        </div>
                        <div class="field">
                            <label for="new_password">"New password"</label>
                            password_input(id: "new_password", autocomplete: "new-password", min: Some(8))
                            <span class="help">"At least 8 characters. Other sessions are signed out."</span>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">"Change password"</button></div>
                    </form>
                </details>
                <form method="post" action="/logout" class="signout">
                    <button class="pill small" type="submit">icon(name: "signout") "Sign out"</button>
                </form>
            </section>
            <p class="dim about">"PULL " (env!("CARGO_PKG_VERSION"))</p>
        </main>
    })
}

#[derive(Deserialize)]
pub struct ZoneForm {
    zone: String,
}

#[route(POST "./zone")]
pub async fn save_zone(cx: &Cx, Form(f): Form<ZoneForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).set_time_zone(&f.zone).await {
        Ok(()) => Ok(back("/settings", "saved", "Time zone saved")),
        Err(e) => Ok(back("/settings", "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct AddHubForm {
    name: String,
    zone: String,
}

#[route(POST "./add-hub")]
pub async fn add_hub(cx: &Cx, Form(f): Form<AddHubForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).create_hub_in(&f.name, &f.zone).await {
        Ok((d, token)) => {
            let key = stash_token(&d.name, token);
            Ok(see_other(format!("/settings/hubs/{}?token={key}", d.id)))
        }
        Err(e) => Ok(back("/settings", "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct AddDeviceForm {
    name: String,
    kind: String,
}

#[route(POST "./add-device")]
pub async fn add_device(cx: &Cx, Form(f): Form<AddDeviceForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let kind = if f.kind == "agent" { pull_service::DeviceKind::Agent } else { pull_service::DeviceKind::Phone };
    match pull(cx).create_device(kind, &f.name).await {
        Ok((d, token)) => Ok(see_other(format!("/settings?token={}", stash_token(&d.name, token)))),
        Err(e) => Ok(back("/settings", "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct IdForm {
    id: String,
}

#[route(POST "./revoke")]
pub async fn revoke(cx: &Cx, Form(f): Form<IdForm>) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).revoke_device(&f.id).await?;
    Ok(back("/settings", "saved", "Revoked"))
}

#[derive(Deserialize)]
pub struct PasswordForm {
    current: String,
    new_password: String,
}

#[route(POST "./password")]
pub async fn change_password(cx: &Cx, Form(f): Form<PasswordForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let keep = session_hash(cx).await?.unwrap_or_default();
    match pull(cx).change_password(&f.current, &f.new_password, &keep).await {
        Ok(()) => Ok(back("/settings", "saved", "Password changed")),
        Err(pull_service::Error::Unauthorized) => Ok(back("/settings", "error", "The current password is wrong.")),
        Err(e) => Ok(back("/settings", "error", &user_error(e)?)),
    }
}
