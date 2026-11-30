//! One hub: name, time zone, next bean, token.

pub mod logs;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, module_param, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::{Msg, settings::TokenQuery},
    app::beans::bean_id::hub_screen,
    ui::{back, bag_meta, drop_icon, file_url, guard, icon, notices, pull, seen, stash_token, take_token, token_card, user_error, zone_select},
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
    let tz = p.local_tz().await;
    // What the hub shows now: the picked bag, as on its ready screen.
    let picked = h.pick_bean_id.as_deref().and_then(|pid| beans.iter().find(|b| b.row.id == pid)).cloned();
    let picked_cutout = match &picked {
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
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>(&h.name)</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some(c) = &crash {
                <a class="notice amber link" href=(format!("{}/logs/{}", here(&id), c.id))>"Crashed " (crate::ui::date_label(&tz, c.created_at)) ", " (crate::ui::hm(&tz, c.created_at)) ". Its logs are here."</a>
            }
            if let Some((_, t)) = &token {
                token_card(label: h.name.clone(), token: t.clone(), hint: "Shown once. Enter it with this server's address on the hub's setup page.")
            }
            <section class="card hub-hero">
                <div class="hub-hero-screen">
                    if let Some(b) = &picked {
                        hub_screen(light: false, name: b.row.name.clone(), origin: b.row.origin.clone(), target_g: Some(b.row.target_g), tag: if b.shots == 0 { "New bag" } else { "" }, cutout: picked_cutout.clone())
                    } else {
                        hub_screen(light: false, name: "No bean picked".to_owned(), origin: String::new(), target_g: None, tag: "", cutout: None)
                    }
                </div>
                <div class="hub-hero-body">
                    <div class="hub-status">
                        if !seen_dot.is_empty() { <span class=(seen_dot)></span> }
                        <span>(if online { "Online, listening".to_owned() } else { capitalize(&seen_text) })</span>
                    </div>
                    <div class="rows">
                        <div class="r"><span class="l">"Next bean"</span>
                            <span>
                                if let Some(b) = &picked {
                                    <a href=(format!("/beans/{}", b.row.id))>(&b.row.name)</a>
                                    <span class="secondary">(if h.pick_seen_at.is_some() { " · on the hub" } else { " · not fetched yet" })</span>
                                } else { "None" }
                            </span>
                        </div>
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

            <section class="card">
                <div class="section-head"><h2>"Next bean"</h2></div>
                <p class="secondary">"Shared with the hub: whichever picks last wins."</p>
                <form method="post" action=(format!("{}/pick", here(&id))) data-autosubmit-form="" class="bean-pick">
                    <fieldset>
                        <legend class="visually-hidden">"Next bean"</legend>
                        for b in &beans {
                            <label class="choice">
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
                                    <span class="secondary">(b.roaster_name.clone().map(|r| format!("{r} · ")).unwrap_or_default()) (bag_meta(&tz, b))</span>
                                </span>
                                <span class="grams"><span class="n">(b.row.target_g)</span><span class="unit">"g"</span></span>
                            </label>
                        }
                        <label class="choice none">
                            <input type="radio" name="bean_id" value="" checked=(h.pick_bean_id.is_none())>
                            <span class="what"><span class="name">"None"</span></span>
                        </label>
                    </fieldset>
                    <noscript><button class="pill small" type="submit">"Pick"</button></noscript>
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
                        <noscript><button class="pill small" type="submit">"Save"</button></noscript>
                    </form>
                </section>
            }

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
                    <div class="actions"><button class="pill main" type="submit">"Save"</button></div>
                </form>
            </section>

            <section class="card">
                <div class="section-head"><h2>"Logs"</h2>
                    <div class="head-actions">
                        if !logs.is_empty() {
                            <form method="post" action=(format!("{}/logs-clear", here(&id))) data-confirm=(format!("Delete all {} logs from {}?", logs.len(), h.name))>
                                <button class="pill small danger" type="submit">"Delete all"</button>
                            </form>
                        }
                        <form method="post" action=(format!("{}/logs-request", here(&id)))><button class="pill small" type="submit">"Get logs"</button></form>
                    </div>
                </div>
                if let Some(at) = h.logs_wanted {
                    <p class="calm">"Asked at " (crate::ui::hm(&tz, at)) ". The hub sends its logs when it next wakes" (if online { " (it's listening, so within seconds)." } else { "." })</p>
                } else if logs.is_empty() {
                    <p class="secondary">"No logs yet. The hub sends them on request, and on its own after a crash."</p>
                }
                <ul class="list">
                    for l in &logs {
                        <li>
                            <a href=(format!("{}/logs/{}", here(&id), l.id))>
                                <span class="what">
                                    <span>(crate::ui::date_label(&tz, l.created_at)) ", " (crate::ui::hm(&tz, l.created_at))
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

            <section class="card">
                <details class="add">
                    <summary class="pill small">icon(name: "trash") "Delete shots by time"</summary>
                    <p class="secondary">"For bench runs: deletes every shot this hub saved between the two times, for good, with their curves. Its logs stay; other hubs aren't touched."</p>
                    <form class="form" method="post" action=(format!("{}/shots-delete", here(&id))) data-confirm=(format!("Delete all of {}'s shots in that time, for good?", h.name))>
                        <div class="field-row two">
                            <div class="field"><label for="del-from">"From"</label><input id="del-from" name="from" type="datetime-local" required=""></div>
                            <div class="field"><label for="del-to">"To"</label><input id="del-to" name="to" type="datetime-local" required=""></div>
                        </div>
                        <span class="help">"In this server's time zone; the shot's start time counts."</span>
                        <div class="actions"><button class="pill danger" type="submit">"Delete shots"</button></div>
                    </form>
                </details>
            </section>

            <div class="danger-row">
                <form method="post" action=(format!("{}/token", here(&id))) data-confirm="Replace this hub's token? The hub stops syncing until the new one is entered on its setup page.">
                    <button class="pill small" type="submit">icon(name: "key") "New token"</button>
                </form>
                <form method="post" action=(format!("{}/remove", here(&id))) data-confirm=(format!("Remove {}? Its shots stay.", h.name))>
                    <button class="pill small danger" type="submit">icon(name: "trash") "Remove hub"</button>
                </form>
            </div>
        </main>
    })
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

#[derive(Deserialize)]
pub struct RangeForm {
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
}

/// "2026-11-28T22:55" (local) → seconds since the local epoch.
fn local_seconds(v: &str) -> Option<i64> {
    let (d, t) = v.trim().split_once('T')?;
    let mut ymd = d.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, dd) = (ymd.next()??, ymd.next()??, ymd.next()??);
    let mut hm = t.split(':').map(|x| x.parse::<i64>().ok());
    let (h, mi) = (hm.next()??, hm.next()??);
    let s = hm.next().flatten().unwrap_or(0);
    Some(pull_domain::rules::days_from_civil(y, m, dd) * 86400 + h * 3600 + mi * 60 + s)
}

#[route(POST "./shots-delete")]
pub async fn shots_delete(cx: &Cx, Form(f): Form<RangeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    let p = pull(cx);
    let tz = p.local_tz().await;
    let (Some(a), Some(b)) = (local_seconds(&f.from), local_seconds(&f.to)) else {
        return Ok(back(&here(&id), "error", "Enter both times."));
    };
    // The end minute counts whole.
    match p.delete_hub_shots(&id, tz.local_to_unix(a), tz.local_to_unix(b) + 59).await {
        Ok(n) => Ok(back(&here(&id), "saved", &format!("{n} shots deleted"))),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}

#[route(POST "./logs-clear")]
pub async fn logs_clear(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = hub_id(cx)?.clone();
    let n = pull(cx).store().delete_hub_logs(&id).await?;
    Ok(back(&here(&id), "saved", &format!("{n} logs deleted")))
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
