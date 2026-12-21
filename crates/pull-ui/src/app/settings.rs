//! Settings: the app (hubs, phones, assistants, notifications, time zone,
//! appearance). Who you are and how you sign in is in Account.

pub mod firmware;
pub mod brewers;
pub mod grinders;
pub mod hubs;
pub mod keys;
pub mod kettles;
pub mod machines;
pub mod pair;
pub mod prep;
pub mod recipes;
pub mod roast;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{Slot, content::Form, error::{SeeOther, see_other}, layout, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{ask, back, guard, icon, notices, pull, seen, stash_token, take_token, token_card, user_error, zone_select},
};

/// The sections of Settings, as the side nav lists them.
const SECTIONS: [(&str, &str); 6] =
    [("general", "General"), ("devices", "Devices"), ("beans", "Beans and prep"), ("notifications", "Notifications"), ("keys", "API keys"), ("firmware", "Firmware")];

/// The section a settings sub-page belongs to (None: the overview itself).
fn section_of(path: &str) -> Option<&'static str> {
    let rest = path.strip_prefix("/settings/")?;
    Some(match rest.split('/').next()? {
        "hubs" | "machines" | "kettles" | "pair" => "devices",
        "grinders" | "prep" | "roast" | "brewers" | "recipes" => "beans",
        "keys" => "keys",
        "firmware" => "firmware",
        _ => return None,
    })
}

/// A list's item page (`/settings/recipes/{id}`, or `new`): the list it
/// belongs to, for a second "List ›" crumb that stands in for its back link.
fn list_of(path: &str) -> Option<(&'static str, &'static str)> {
    let mut parts = path.strip_prefix("/settings/")?.trim_end_matches('/').split('/');
    let list = parts.next()?;
    parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some(match list {
        "grinders" => ("/settings/grinders", "Grinders"),
        "prep" => ("/settings/prep", "Prep tools"),
        "brewers" => ("/settings/brewers", "Brewers"),
        "recipes" => ("/settings/recipes", "Recipes"),
        _ => return None,
    })
}

/// Every settings page on wide screens: the side nav, the current section
/// marked, and the page in the slot (a sub-page gets "Section ›" above it).
/// On the phone only the slot shows, as before.
#[layout]
async fn shell(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let path = topcoat::router::request::uri(cx).path();
    let cur = section_of(path);
    // A page that is its section (Firmware) needs no "Firmware ›" above its title.
    let label = cur.filter(|_| path.trim_end_matches('/') != "/settings/firmware").and_then(|c| SECTIONS.iter().find(|(id, _)| *id == c)).map(|(_, l)| *l);
    let list = list_of(path);
    let shell_class = match (label.is_some(), list.is_some()) {
        (true, true) => "settings-shell has-crumb in-list",
        (true, false) => "settings-shell has-crumb",
        _ => "settings-shell",
    };
    Ok(view! {
        <div class=(shell_class)>
            <nav class="settings-nav" aria-label="Settings sections">
                for (id, l) in SECTIONS {
                    // Firmware is a page of its own: the nav opens it in the slot.
                    <a href=(if id == "firmware" { "/settings/firmware".to_owned() } else { format!("/settings#{id}") }) class=(if cur == Some(id) { "on" } else { "" }) aria-current=((cur == Some(id)).then_some("true"))>(l)</a>
                }
            </nav>
            <div class="settings-slot">
                if let (Some(c), Some(l)) = (cur, label) {
                    <a class="crumb" href=(format!("/settings#{c}"))>(l) icon(name: "next")</a>
                }
                if let Some((href, l)) = list {
                    <a class="crumb" href=(href)>(l) icon(name: "next")</a>
                }
                (slot)
            </div>
        </div>
    })
}

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct TokenQuery {
    pub token: Option<String>,
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let token = query_params::<TokenQuery>(cx)?.clone().token.and_then(|k| take_token(&k));
    let zone = p.time_zone().await;
    let hubs = p.hubs().await?;
    // Archived machines last (kept for their shots).
    let mut machines = p.machines().await?;
    machines.sort_by_key(|m| m.archived_at.is_some());
    let kettles = p.kettles().await?;
    let fw = p.firmware().await?;
    let devices: Vec<pull_service::Device> = p.devices().await?.into_iter().filter(|d| d.kind != "hub" && d.revoked_at.is_none()).collect();
    let phones: Vec<pull_service::Device> = devices.into_iter().filter(|d| d.kind == "phone").collect();
    let keys = p.store().api_keys().await?;
    let prep_tools = p.prep_tools().await?;
    let grinder_summary = {
        let gs = p.grinders().await?;
        let names: Vec<String> = gs.iter().filter(|g| g.archived_at.is_none()).map(|g| if g.default_for_new { format!("{} (default)", g.name) } else { g.name.clone() }).collect();
        if names.is_empty() { "None yet".to_owned() } else { names.join(" · ") }
    };
    let brewer_summary = {
        let names: Vec<String> = p.brewers().await?.into_iter().filter(|w| w.archived_at.is_none()).map(|w| w.name).collect();
        if names.is_empty() { "Dripper, AeroPress, French press…".to_owned() } else { names.join(" · ") }
    };
    let recipe_summary = {
        let rs: Vec<pull_store::Recipe> = p.recipes().await?.into_iter().filter(|r| r.archived_at.is_none()).collect();
        match rs.len() {
            0 => "Free text with timed steps".to_owned(),
            1 => "1 recipe".to_owned(),
            n => format!("{n} recipes"),
        }
    };
    let rest_summary = {
        let w = p.rest_windows().await?;
        pull_domain::roast::LEVELS.iter().filter_map(|(k, l)| w.get(k).map(|(f, t)| format!("{l} {f}–{t}"))).collect::<Vec<_>>().join(" · ") + " days"
    };
    let connectors = p.store().connectors().await?;
    let online: Vec<bool> = hubs.iter().map(|h| p.hub_online(&h.id)).collect();
    let mut crashed: Vec<Option<i64>> = Vec::new();
    for h in &hubs {
        crashed.push(p.store().unseen_crash(&h.id).await?.map(|l| l.created_at));
    }
    let tz = p.local_tz().await;
    let push_subs = p.push_subscriptions().await?;
    let mcp_url = format!("{}/mcp", p.base_url(topcoat::router::request::headers(cx).get("host").and_then(|v| v.to_str().ok())));
    Ok(view! {
        <main id="main" class="settings-page">
            <div class="page-head"><h1>"Settings"</h1></div>
            <div class="settings-layout">
            <div class="settings-body">
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some((label, t)) = &token {
                token_card(label: label.clone(), token: t.clone(), hint: "Shown once. Copy it now: only its hash is stored.")
            }

            <div class="sgroup" id="general">
            <h2 class="group">"General"</h2>
            <section class="card">
                <div class="setting">
                    <div class="what"><span>"Time zone"</span><span class="secondary">"For dates and times on these pages."</span></div>
                </div>
                <form class="form" method="post" action="/settings/zone" data-autosubmit-form="">
                    <div class="field">
                        <label class="visually-hidden" for="zone">"Time zone"</label>
                        zone_select(id: "zone", name: "zone", selected: zone.clone())
                    </div>
                    <noscript><button class="pill" type="submit">icon(name: "check") "Save"</button></noscript>
                </form>
                <div class="setting sep">
                    <div class="what"><span>"Appearance"</span><span class="secondary">"For this browser."</span></div>
                    <div class="seg" role="radiogroup" aria-label="Appearance" data-theme-pick="">
                        <label><input type="radio" name="theme" value="auto">"Auto"</label>
                        <label><input type="radio" name="theme" value="dark">"Dark"</label>
                        <label><input type="radio" name="theme" value="light">"Light"</label>
                    </div>
                </div>
            </section>

            </div>
            <div class="sgroup" id="devices">
            <h2 class="group">"Devices"</h2>
            <section class="card">
                <div class="section-head"><h2>icon(name: "hub") "Hubs"</h2></div>
                if hubs.is_empty() { <p class="secondary">"No hubs yet."</p> }
                <ul class="list">
                    for ((h, on), crash) in hubs.iter().zip(online.iter()).zip(crashed.iter()) {
                        <li>
                            <a href=(format!("/settings/hubs/{}", h.id))>
                                <span class="what"><span>(&h.name)</span>
                                    <span class="secondary">
                                        <span class=(if *on { "dot green" } else { seen(h.last_seen_at).1 })></span>
                                        // Online: the hub has its live connection open.
                                        if *on { "Online" } else { (seen(h.last_seen_at).0) }
                                        if !h.tz_name.is_empty() { " · " (pull_domain::zone::city(&h.tz_name)) }
                                        if let Some(b) = crate::ui::battery_text(h.battery_percent, h.power.as_deref()) {
                                            " · "
                                            if crate::ui::battery_low(h.battery_percent, h.power.as_deref()) { <span class="badge amber">"Battery " (b)</span> } else { (b) }
                                        }
                                        if let Some(t) = crash { " · " <span class="badge amber">"Crashed " crate::dates::when(d: crate::dates::Dated::at(&tz, *t).lower())</span> }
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
                        <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add hub"</button></div>
                    </form>
                </details>
            </section>

            <section class="card">
                <div class="section-head"><h2>icon(name: "machine") "Machines"</h2></div>
                if machines.is_empty() {
                    <p class="secondary">"Add your espresso machine and its BLE token, so the hub and the app can talk to it."</p>
                }
                <ul class="list">
                    for m in &machines {
                        <li class=(if m.archived_at.is_some() { "archived" } else { "" })>
                            <a href=(format!("/settings/machines/{}", m.id))>
                                <span class="what"><span>(&m.name)</span>
                                    <span class="secondary">
                                        if m.archived_at.is_some() {
                                            "Archived · " (if m.shots == 1 { "1 shot".to_owned() } else { format!("{} shots", m.shots) })
                                        } else {
                                            if !m.model.is_empty() { (&m.model) " · " }
                                            if m.ble_token.is_some() { <span class="dot green"></span> "Token set" } else { <span class="dot amber"></span> "No token" }
                                        }
                                    </span>
                                </span>
                                icon(name: "next")
                            </a>
                        </li>
                    }
                </ul>
                <details class="add">
                    <summary class="pill small">icon(name: "plus") "Add a machine"</summary>
                    <form class="form" method="post" action="/settings/add-machine">
                        <div class="field-row two">
                            <div class="field">
                                <label for="m-name">"Name"</label>
                                <input id="m-name" name="name" required="" maxlength="60" placeholder="Micra">
                            </div>
                            <div class="field">
                                <label for="m-model">"Model"</label>
                                <input id="m-model" name="model" maxlength="60" value="Linea Micra">
                            </div>
                        </div>
                        <div class="field">
                            <label for="m-serial">"Serial number"</label>
                            <input id="m-serial" name="serial" maxlength="60" autocomplete="off" autocapitalize="characters" spellcheck="false">
                        </div>
                        <div class="field">
                            <label for="m-token">"BLE token"</label>
                            crate::ui::ble_token_input(id: "m-token", required: false)
                            <span class="help">"From Apollo 2's lmtoken. Only the hub and the app get it; it changes only when the machine is paired again. Can be added later."</span>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add machine"</button></div>
                    </form>
                </details>
            </section>

            <section class="card">
                <div class="section-head"><h2>icon(name: "kettle") "Kettles"</h2></div>
                if kettles.is_empty() {
                    <p class="secondary">"What heats a filter brew's water. A smart kettle shows its temperature on the brew screen and takes the recipe's temperature."</p>
                }
                <ul class="list">
                    for k in &kettles {
                        <li class=(if k.archived_at.is_some() { "archived" } else { "" })>
                            <a href=(format!("/settings/kettles/{}", k.id))>
                                <span class="what"><span>(&k.name)</span>
                                    <span class="secondary">
                                        if k.archived_at.is_some() { "Archived · " }
                                        (k.kind_label().unwrap_or("Plain kettle"))
                                        if k.default_for_new { " · Default" }
                                        " · " (crate::app::settings::kettles::plural(k.brews))
                                    </span>
                                </span>
                                icon(name: "next")
                            </a>
                        </li>
                    }
                </ul>
                <div class="actions top-gap"><a class="pill small" href="/settings/kettles/new">icon(name: "plus") "Add a kettle"</a></div>
            </section>

            <section class="card">
                <div class="section-head"><h2>icon(name: "phone") "Apple devices"</h2></div>
                if phones.is_empty() {
                    <p class="secondary">"iPhone, Apple Watch and iPad: sign in on the PULL app with your username and password, or pair it with a code. A watch pairs through its iPhone."</p>
                }
                <ul class="list">
                    for d in &phones {
                        device_row(d: d.clone())
                    }
                </ul>
                <div class="actions top-gap">
                    <form method="post" action="/settings/pair"><button class="pill small" type="submit">icon(name: "plus") "Pair a device"</button></form>
                </div>
            </section>

            </div>
            <div class="sgroup" id="beans">
            <h2 class="group">"Beans and prep"</h2>
            <section class="card">
                <ul class="list">
                    <li>
                        <a href="/settings/roast">
                            <span class="what"><span>"Resting windows"</span>
                                <span class="secondary">(rest_summary.clone())</span>
                            </span>
                            icon(name: "next")
                        </a>
                    </li>
                    <li>
                        <a href="/settings/grinders">
                            <span class="what"><span>"Grinders"</span>
                                <span class="secondary">(grinder_summary.clone())</span>
                            </span>
                            icon(name: "next")
                        </a>
                    </li>
                    <li>
                        <a href="/settings/prep">
                            <span class="what"><span>"Prep tools"</span>
                                <span class="secondary">
                                    if prep_tools.is_empty() { "Distributor, WDT, tamp, papers… with their settings" }
                                    (prep_tools.iter().filter(|t| t.archived_at.is_none()).map(|t| t.name.clone()).collect::<Vec<_>>().join(" · "))
                                </span>
                            </span>
                            icon(name: "next")
                        </a>
                    </li>
                    <li>
                        <a href="/settings/brewers">
                            <span class="what"><span>"Brewers"</span>
                                <span class="secondary">(brewer_summary.clone())</span>
                            </span>
                            icon(name: "next")
                        </a>
                    </li>
                    <li>
                        <a href="/settings/recipes">
                            <span class="what"><span>"Recipes"</span>
                                <span class="secondary">(recipe_summary.clone())</span>
                            </span>
                            icon(name: "next")
                        </a>
                    </li>
                </ul>
            </section>

            </div>
            <div class="sgroup" id="notifications">
            <h2 class="group">"Notifications"</h2>
            <section class="card" data-push="">
                <div class="section-head"><h2>icon(name: "bell") "When a shot is saved"</h2></div>
                <p class="secondary">"Weight, bean and time, on every device you turn this on."</p>
                <ul class="list">
                    for sub in &push_subs {
                        <li class="row">
                            <span class="what"><span>(if sub.name.is_empty() { "Browser" } else { &sub.name })</span>
                                <span class="secondary">"Since " crate::dates::when(d: crate::dates::Dated::on(&tz, sub.created_at).lower())
                                    if sub.failures > 0 { " · " (sub.failures) " failed" }
                                </span>
                            </span>
                            <form method="post" action="/push/remove">
                                <input type="hidden" name="id" value=(&sub.id)>
                                <button class="icon-btn danger" type="submit" aria-label="Remove">icon(name: "trash")</button>
                            </form>
                        </li>
                    }
                </ul>
                <p class="notice amber" role="alert" hidden="" data-push-msg=""></p>
                <div class="actions top-gap">
                    <button class="pill small" type="button" data-push-toggle="" hidden="">icon(name: "plus") "Turn on here"</button>
                    if !push_subs.is_empty() {
                        <form method="post" action="/push/test"><button class="pill small" type="submit">icon(name: "bell") "Send a test"</button></form>
                    }
                </div>
                <p class="help" data-push-ios="" hidden="">"On iPhone: Share → Add to Home Screen, open PULL from there, then turn notifications on."</p>
                <p class="help" data-push-insecure="" hidden="">"Notifications need the HTTPS address (or localhost)."</p>
            </section>

            </div>
            <div class="sgroup" id="keys">
            <span id="connections"></span>
            <h2 class="group">"API keys"</h2>
            <section class="card">
                <div class="section-head"><h2>icon(name: "key") "API keys"</h2></div>
                <p class="secondary">"For scripts and assistants. Each key does only what was ticked when it was made, and never sees the BLE token or the La Marzocco login. Phones and hubs have their own lists."</p>
                <p class="secondary">"To connect Claude or another assistant, add a custom connector with this URL. It signs in here, asks what it may do, and then shows in this list."</p>
                <div class="copy-row">
                    <div class="token" id="mcp-url">(&mcp_url)</div>
                    <button class="icon-btn" type="button" data-copy="mcp-url" aria-label="Copy the URL">icon(name: "copy")</button>
                </div>
                <ul class="list">
                    for k in &keys {
                        <li>
                            <a href=(format!("/settings/keys/{}", k.id))>
                                <span class="what"><span>(&k.name)</span>
                                    <span class="secondary">(crate::ui::scope_summary(&k.scopes)) " · " (k.last_used_at.map(|t| format!("used {}", seen(Some(t)).0.trim_start_matches("seen "))).unwrap_or_else(|| "not used yet".into()))
                                        if let Some(e) = k.expires_at { " · " if e <= pull_service::now() { "expired" } else { "until " crate::dates::when(d: crate::dates::Dated::on(&tz, e).lower()) } }</span>
                                </span>
                                icon(name: "next")
                            </a>
                        </li>
                    }
                    for c in &connectors {
                        <li>
                            <a href=(format!("/settings/keys/{}", c.id))>
                                <span class="what"><span>(&c.client) <span class="badge">"Connector"</span></span>
                                    <span class="secondary">(crate::ui::scope_summary(&c.scopes.clone().map(|s| pull_domain::scopes::normalize(&s)).unwrap_or_default())) " · " (seen(c.last_seen_at).0)</span>
                                </span>
                                icon(name: "next")
                            </a>
                        </li>
                    }
                </ul>
                <details class="add">
                    <summary class="pill small">icon(name: "plus") "Make a key"</summary>
                    <form class="form" method="post" action="/settings/add-key">
                        <div class="field-row two">
                            <div class="field">
                                <label for="key-name">"Name"</label>
                                <input id="key-name" name="name" required="" maxlength="60" placeholder="ota-release.sh">
                            </div>
                            <div class="field">
                                <label for="key-exp">"Expires"</label>
                                <select id="key-exp" name="expires">
                                    <option value="">"Never"</option>
                                    <option value="30">"In 30 days"</option>
                                    <option value="90">"In 90 days"</option>
                                    <option value="365">"In a year"</option>
                                </select>
                            </div>
                        </div>
                        <fieldset class="scopes">
                            <legend class="label">"It may"</legend>
                            for (name, what, _) in pull_domain::scopes::SCOPES {
                                <label class="check"><input type="checkbox" name=(format!("grant:{name}")) value="1"><span class="scope"><span>(what)</span><code class="dim">(name)</code></span></label>
                            }
                        </fieldset>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "key") "Make key"</button></div>
                    </form>
                </details>
            </section>

            </div>
            // On wide screens the nav opens /settings/firmware itself; this
            // row is the phone's (and no-JS) way there.
            <div class="sgroup phone-only" id="firmware">
            <span id="maintenance"></span>
            <h2 class="group">"Firmware"</h2>
            <section class="card">
                <ul class="list">
                    <li>
                        <a href="/settings/firmware">
                            <span class="what"><span>"Hub and ShotStopper updates"</span>
                                <span class="secondary">
                                    // Exactly this instance's channels, by their real names.
                                    if fw.channels.is_empty() { "Nothing served yet" }
                                    for (i, c) in fw.channels.iter().enumerate() {
                                        if i > 0 { " · " }
                                        (&c.channel) " " (fw.serving(&c.channel).map(|(_, r)| r.version.clone()).unwrap_or_else(|| "–".into()))
                                    }
                                </span>
                            </span>
                            icon(name: "next")
                        </a>
                    </li>
                </ul>
            </section>
            </div>
            </div>
            </div>
            <p class="dim about">"PULL " (env!("CARGO_PKG_VERSION"))</p>
        </main>
    })
}

#[topcoat::view::component]
async fn device_row(cx: &Cx, d: pull_service::Device) -> Result<impl View> {
    Ok(view! {
        <li class="row">
            <span class="what"><span>(&d.name)</span><span class="secondary">
                if let Some(platform) = crate::ui::apple_platform_label(d.platform.as_deref()) { (platform) " · " }
                (seen(d.last_seen_at).0)
            </span></span>
            <form method="post" action="/settings/revoke">
                ask(q: format!("Revoke {}?", d.name), detail: "It's signed out and can't sign in any more. Pairing it again gives it a new sign-in.", ok: "Revoke", kind: "danger")
                <input type="hidden" name="id" value=(&d.id)>
                <button class="icon-btn danger" type="submit" aria-label=(format!("Revoke {}", d.name))>icon(name: "trash")</button>
            </form>
        </li>
    })
}

#[derive(Deserialize)]
pub struct AddKeyForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    expires: String,
    #[serde(flatten)]
    rest: std::collections::HashMap<String, String>,
}

#[route(POST "./add-key")]
pub async fn add_key(cx: &Cx, Form(f): Form<AddKeyForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let scopes: Vec<&str> = f.rest.keys().filter_map(|k| k.strip_prefix("grant:")).collect();
    let expires = f.expires.parse::<i64>().ok().filter(|d| *d > 0).map(|d| pull_service::now() + d * 86400);
    match pull(cx).store().create_api_key(&f.name, &scopes.join(" "), expires).await {
        Ok((k, token)) => Ok(see_other(format!("/settings?token={}", stash_token(&k.name, token)))),
        Err(e) => Ok(back("/settings", "error", &user_error(pull_service::Error::from(e))?)),
    }
}

#[route(POST "./pair")]
pub async fn new_pairing(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let (code, _) = pull(cx).new_pairing_code().await?;
    Ok(see_other(format!("/settings/pair?code={code}")))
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
pub struct AddMachineForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    serial: String,
    #[serde(default)]
    ble_token: String,
}

#[route(POST "./add-machine")]
pub async fn add_machine(cx: &Cx, Form(f): Form<AddMachineForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let input = pull_service::MachineInput { name: Some(f.name), model: Some(f.model), serial: Some(f.serial), ble_token: Some((!f.ble_token.trim().is_empty()).then_some(f.ble_token)), ..Default::default() };
    match pull(cx).create_machine(&input).await {
        Ok(m) => Ok(see_other(format!("/settings/machines/{}?saved=Machine+added", m.id))),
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
