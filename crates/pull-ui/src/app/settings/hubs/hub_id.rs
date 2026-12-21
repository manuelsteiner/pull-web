//! One hub: name, time zone, next bean, token.

pub mod logs;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, module_param, page, query_params, route},
    view::{View, ViewExt, view},
};

use crate::{
    app::{Msg, settings::TokenQuery},
    app::beans::bean_id::hub_screen,
    ui::{ask, back, bag_left, drop_icon, file_url, guard, icon, notices, pull, seen, stash_token, take_token, token_card, user_error, zone_select},
};

module_param!(pub hub_id: String else bad_request);

/// The bag the hub shows without a pick (`Carousel::build` in pull-hub):
/// the last pulled, else the newest.
fn hub_fallback(beans: &[pull_store::Bean]) -> Option<&pull_store::Bean> {
    beans
        .iter()
        .filter(|b| b.last_pulled_at.is_some())
        .max_by_key(|b| (b.last_pulled_at, b.row.id.clone()))
        .or_else(|| beans.iter().max_by_key(|b| (b.row.created_at, b.row.id.clone())))
}

/// The hub's tag for a bag that isn't the pick ("PULLED YESTERDAY").
fn pulled_tag(b: &pull_store::Bean, tz: &pull_domain::tz::Tz, today: i64) -> String {
    match b.last_pulled_at.map(|t| today - tz.day(t)) {
        None => "New bag".into(),
        Some(..=0) => "Pulled today".into(),
        Some(1) => "Pulled yesterday".into(),
        Some(n) => format!("Pulled {n} days ago"),
    }
}

fn here(id: &str) -> String {
    format!("/settings/hubs/{id}")
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = hub_id(cx)?.clone();
    if id == "new" {
        let msg = query_params::<Msg>(cx)?.clone();
        let zone = p.time_zone().await;
        return Ok(view! {
            <main id="main" class="narrow">
                <a class="back" href="/settings">icon(name: "back") "Settings"</a>
                <div class="page-head"><h1>"New hub"</h1></div>
                notices(saved: msg.saved.clone(), error: msg.error.clone())
                <p class="secondary lead">"A hub sits by the machine and records every shot. Adding it here gives you its token, which you enter on the hub's setup page."</p>
                <form class="form" method="post" action="/settings/add-hub">
                    <section class="card form">
                        <div class="field">
                            <label for="hub-name">"Name"</label>
                            <input id="hub-name" name="name" required="" maxlength="60" placeholder="Kitchen">
                        </div>
                        <div class="field">
                            <label for="hub-zone">"Time zone"</label>
                            zone_select(id: "hub-zone", name: "zone", selected: zone.clone())
                            <span class="help">"The hub's clock; it follows summer time on its own."</span>
                        </div>
                    </section>
                    <div class="actions">
                        <button class="pill main" type="submit">icon(name: "plus") "Add hub"</button>
                        <a class="pill" href="/settings#devices">icon(name: "close") "Cancel"</a>
                    </div>
                </form>
            </main>
        }
        .boxed());
    }
    let h = match p.store().hub(&id).await {
        Ok(h) => h,
        Err(_) => return Err(topcoat::router::error::not_found().into()),
    };
    let mut beans = p.beans_in_order(Some(false), &p.local_tz().await).await?;
    // As on the hub: bags in the freezer aren't offered.
    let day = p.local_tz().await.day(pull_service::now());
    beans.retain(|b| !b.frozen(day));
    let msg = query_params::<Msg>(cx)?.clone();
    let token = query_params::<TokenQuery>(cx)?.clone().token.and_then(|k| take_token(&k));
    let online = p.hub_online(&id);
    let zone = if h.tz_name.is_empty() { pull_domain::zone::guess(&h.tz).unwrap_or("Europe/Vienna").to_owned() } else { h.tz_name.clone() };
    let (seen_text, seen_dot) = seen(h.last_seen_at);
    let machines = p.machines().await?;
    let machine = p.hub_machine(h.machine_id.as_deref()).await?;
    let tz = p.local_tz().await;
    // What the hub shows now, as on its ready screen: the pick, else (no pick,
    // or the next shot used it up) the bag it falls back to.
    let picked = h.pick_bean_id.as_deref().and_then(|pid| beans.iter().find(|b| b.row.id == pid)).cloned();
    let fallback = hub_fallback(&beans).cloned();
    let today = tz.day(pull_service::now());
    let fallback_tag = fallback.as_ref().map(|b| pulled_tag(b, &tz, today)).unwrap_or_default();
    let shown = picked.clone().or_else(|| fallback.clone());
    let picked_cutout = match &shown {
        Some(b) => p.images(&b.row.id).await?.into_iter().find(|i| i.role == "cutout"),
        None => None,
    };
    let fw_serving = p.firmware().await?.serving("hub").map(|(_, r)| (r.version.clone(), r.build));
    let logs = p.store().hub_logs(&id).await?;
    // Logs carry the hub's build number; people see its version.
    let fw_versions: std::collections::HashMap<i64, String> = p.firmware().await?.releases.into_iter().filter(|r| r.product == "hub").map(|r| (r.build, r.version)).collect();
    let log_versions: std::collections::HashMap<String, String> =
        logs.iter().filter_map(|l| Some((l.id.clone(), l.build.and_then(|b| fw_versions.get(&b).cloned().or_else(|| pull_domain::firmware::version_from_build(b)))?))).collect();
    let crash = p.store().unseen_crash(&id).await?;
    Ok(view! {
        <main id="main" class="cols-page">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>(&h.name)</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some(c) = &crash {
                <a class="notice amber link" href=(format!("{}/logs/{}", here(&id), c.id))>"Crashed " crate::dates::when(d: crate::dates::Dated::at(&tz, c.created_at).lower()) ". Its logs are here."</a>
            }
            if let Some((_, t)) = &token {
                token_card(label: h.name.clone(), token: t.clone(), hint: "Shown once. Enter it with this server's address on the hub's setup page.")
            }
            <section class="card hub-hero">
                <div class="hub-hero-screen follow-theme" data-live-preview="">
                    if let Some(b) = &picked {
                        hub_screen(light: false, name: b.row.name.clone(), origin: b.row.origin_line(), target_g: Some(b.row.target_g), tag: "Picked".to_owned(), cutout: picked_cutout.clone())
                    } else if let Some(b) = &fallback {
                        hub_screen(light: false, name: b.row.name.clone(), origin: b.row.origin_line(), target_g: Some(b.row.target_g), tag: fallback_tag.clone(), cutout: picked_cutout.clone())
                    } else {
                        hub_screen(light: false, name: "No beans".to_owned(), origin: String::new(), target_g: None, tag: String::new(), cutout: None)
                    }
                </div>
                <div class="hub-hero-body">
                    <div class="hub-status">
                        <span class=(if online { "dot green" } else { seen_dot })></span>
                        <span>(if online { "Online".to_owned() } else { capitalize(&seen_text) })</span>
                    </div>
                    <div class="rows">
                        <div class="r"><span class="l">"Next bean"</span>
                            <span>
                                if let Some(b) = &picked {
                                    <a href=(format!("/beans/{}", b.row.id))>(&b.row.name)</a>
                                    <span class="secondary">(if h.pick_seen_at.is_some() { " · picked, on the hub" } else { " · picked, not fetched yet" })</span>
                                } else if let Some(b) = &fallback {
                                    <a href=(format!("/beans/{}", b.row.id))>(&b.row.name)</a>
                                    <span class="secondary">(if b.last_pulled_at.is_some() { " · last pulled" } else { " · newest bag" })</span>
                                } else { "None" }
                            </span>
                        </div>
                        if let Some(b) = crate::ui::battery_text(h.battery_percent, h.power.as_deref()) {
                            <div class="r"><span class="l">"Battery"</span>
                                <span>
                                    if crate::ui::battery_low(h.battery_percent, h.power.as_deref()) { <span class="badge amber">(b)</span> } else { (b) }
                                    // Offline: the reading is from its last check-in.
                                    if !online { if let Some(at) = h.battery_at { <span class="secondary">" · " (seen(Some(at)).0.trim_start_matches("seen ").to_owned())</span> } }
                                </span>
                            </div>
                        }
                        <div class="r"><span class="l">"Firmware"</span>
                            <a href="/settings/firmware">
                                (h.version.clone().unwrap_or_else(|| "Unknown".into()))
                                if let (Some(v), Some((sv, _))) = (&h.version, &fw_serving) { if v != sv { <span class="secondary">" · " (sv) " available"</span> } }
                            </a>
                        </div>
                        <div class="r"><span class="l">"Machine"</span>
                            if let Some(m) = &machine {
                                <a href=(format!("/settings/machines/{}", m.id))>(&m.name) if m.ble_token.is_none() { <span class="secondary">" · no token"</span> }</a>
                            } else if machines.is_empty() {
                                <a href="/settings">"Add one in Settings"</a>
                            } else {
                                <span>"Pick one below"</span>
                            }
                        </div>
                        <div class="r"><span class="l">"Time zone"</span><span>(pull_domain::zone::city(&zone))</span></div>
                    </div>
                </div>
            </section>

            <div class="page-cols"><div class="col-a">
            <section class="card">
                <div class="section-head"><h2>"Next bean"</h2></div>
                <p class="secondary">"Shared with the hub: whichever picks last wins. A pick lasts until the next shot; then the hub starts on the last pulled bag again."</p>
                <form method="post" action=(format!("{}/pick", here(&id))) data-autosubmit-form="" class="bean-pick">
                    <fieldset>
                        <legend class="visually-hidden">"Next bean"</legend>
                        for b in &beans {
                            <label class="choice" data-name=(&b.row.name) data-origin=(b.row.origin_line()) data-target=(b.row.target_g)
                                data-tag="Picked"
                                data-cutout=(b.cutout_id.as_ref().zip(b.cutout_sha.as_ref()).map(|(i, s)| file_url(i, s, "hub")).unwrap_or_default())>
                                <input type="radio" name="bean_id" value=(&b.row.id) checked=(h.pick_bean_id.as_deref() == Some(b.row.id.as_str()))>
                                <span class="thumb">
                                    if let (Some(cid), Some(sha)) = (&b.cutout_id, &b.cutout_sha) {
                                        <img class="cutout" src=(file_url(cid, sha, "hub")) alt="" loading="lazy">
                                    } else if let (Some(cid), Some(sha)) = (&b.cover_id, &b.cover_sha) {
                                        <img class="photo" src=(file_url(cid, sha, "thumb")) alt="" loading="lazy">
                                    } else {
                                        drop_icon(class: "drop faint")
                                    }
                                </span>
                                <span class="what">
                                    <span class="name">(&b.row.name)</span>
                                    <span class="secondary">([b.roaster_name.clone().unwrap_or_default(), bag_left(b)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))</span>
                                </span>
                                <span class="grams"><span class="n">(b.row.target_g)</span><span class="unit">"g"</span></span>
                            </label>
                        }
                        <label class="choice"
                            data-name=(fallback.as_ref().map(|b| b.row.name.clone()).unwrap_or_else(|| "No beans".into()))
                            data-origin=(fallback.as_ref().map(|b| b.row.origin_line()).unwrap_or_default())
                            data-target=(fallback.as_ref().map(|b| b.row.target_g.to_string()).unwrap_or_default())
                            data-tag=(&fallback_tag)
                            data-cutout=(fallback.as_ref().and_then(|b| b.cutout_id.as_ref().zip(b.cutout_sha.as_ref())).map(|(i, s)| file_url(i, s, "hub")).unwrap_or_default())>
                            <input type="radio" name="bean_id" value="" checked=(h.pick_bean_id.is_none())>
                            <span class="thumb">drop_icon(class: "drop faint")</span>
                            <span class="what">
                                <span class="name">(if fallback.as_ref().is_some_and(|b| b.last_pulled_at.is_some()) { "Last pulled" } else { "Newest bag" })</span>
                                <span class="secondary">(fallback.as_ref().map(|b| b.row.name.clone()).unwrap_or_else(|| "No beans yet".into()))</span>
                            </span>
                        </label>
                    </fieldset>
                    <noscript><button class="pill small" type="submit">icon(name: "check") "Pick"</button></noscript>
                </form>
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
                        <noscript><button class="pill small" type="submit">icon(name: "check") "Save"</button></noscript>
                    </form>
                </section>
            }

            <section class="card hub-logs">
                <div class="section-head"><h2>"Logs"</h2>
                    <div class="head-actions">
                        // The main action first, the destructive one last, as in every row.
                        <form method="post" action=(format!("{}/logs-request", here(&id)))><button class="pill small" type="submit">icon(name: "download") "Get logs"</button></form>
                        if !logs.is_empty() {
                            <form method="post" action=(format!("{}/logs-clear", here(&id)))>
                                <button class="pill small danger" type="submit">icon(name: "trash") "Delete all"</button>
                            </form>
                        }
                    </div>
                </div>
                <p class="help">"A log covers the hub's current session: each sleep starts a new one. After a crash the hub sends its last lines by itself."</p>
                if let Some(at) = h.logs_wanted {
                    if online {
                        <p class="calm">"Asked at " crate::dates::when(d: crate::dates::Dated::clock(&tz, at)) ". The hub is online, so its log arrives within seconds."</p>
                    } else {
                        <p class="calm">"Asked at " crate::dates::when(d: crate::dates::Dated::clock(&tz, at)) ". The hub is offline: it sends its log when it next wakes, the log of that new session. What it logged before sleeping is gone, so ask while it's online."</p>
                    }
                } else if logs.is_empty() {
                    <p class="secondary">"No logs yet."</p>
                }
                <ul class="list">
                    for l in &logs {
                        <li>
                            <a href=(format!("{}/logs/{}", here(&id), l.id)) data-sheet-url=(format!("{}/logs/{}", here(&id), l.id)) data-sheet-wide="">
                                <span class="what">
                                    <span>crate::dates::when(d: crate::dates::Dated::at(&tz, l.created_at))
                                        if l.reason == "crash" { " " <span class=(if l.seen_at.is_none() { "badge amber" } else { "badge" })>"Crash"</span> }
                                    </span>
                                    <span class="secondary">(match l.reason.as_str() { "crash" => "After a crash restart".to_owned(), "request" => "On request".to_owned(), other => other.to_owned() })
                                        if let Some(v) = log_versions.get(&l.id) { " · " (v) } " · " (logs::log_id::kb(l.size))</span>
                                </span>
                                icon(name: "next")
                            </a>
                        </li>
                    }
                </ul>
            </section>

            </div><div class="col-b">
            <section class="card">
                <div class="section-head"><h2>"Name and time zone"</h2></div>
                <form method="post" action=(format!("{}/edit", here(&id))) class="form">
                    <div class="field">
                        <label for="name">"Name"</label>
                        <input id="name" name="name" required="" maxlength="60" value=(&h.name)>
                    </div>
                    <div class="field">
                        <label for="zone">"Time zone"</label>
                        zone_select(id: "zone", name: "zone", selected: zone.clone())
                        <span class="help">"The hub's clock; it follows summer time on its own."</span>
                    </div>
                    <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                </form>
            </section>

            <section class="card hub-conn">
                <div class="section-head"><h2>icon(name: "key") "Connection"</h2></div>
                <p class="secondary">"The hub signs in with its own token, entered on its setup page. A new token signs the old one out. Removing the hub revokes it here; its shots and logs stay."</p>
                <div class="button-row">
                <form method="post" action=(format!("{}/token", here(&id)))>
                    ask(q: "Make a new token?", detail: "The old one stops working at once: the hub stops syncing until the new one is entered on its setup page.", ok: "New token", kind: "danger")
                    <button class="pill small" type="submit">icon(name: "key") "New token"</button>
                </form>
                <form method="post" action=(format!("{}/remove", here(&id)))>
                    ask(q: format!("Remove {}?", h.name), detail: "It's signed out and stops syncing. Its shots and logs stay.", ok: "Remove hub", kind: "danger")
                    <button class="pill small danger" type="submit">icon(name: "trash") "Remove hub"</button>
                </form>
                </div>
            </section>
            </div></div>
        </main>
    }
    .boxed())
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[route(POST "./logs-request")]
pub async fn logs_request(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    pull(cx).want_hub_logs(&id).await?;
    Ok(back(&here(&id), "saved", "Asked for logs"))
}

#[route(POST "./logs-clear")]
pub async fn logs_clear(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    let (_, t) = pull(cx).store().delete_hub_logs(&id).await?;
    Ok(crate::ui::undoable(&here(&id), &t))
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
