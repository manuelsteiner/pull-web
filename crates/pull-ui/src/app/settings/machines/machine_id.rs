//! One machine: what La Marzocco's cloud reports and lets you change
//! (power, boilers, pre-brewing, standby, schedule, cleaning), the La
//! Marzocco login, the BLE token (never shown back), name and serial.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, module_param, page, query_params, route},
    view::{View, ViewExt, view},
};

use crate::{
    app::Msg,
    ui::{ask, back, ble_token_input, guard, icon, notices, password_input, pull, seen, user_error},
};

pub mod edit;

module_param!(pub machine_id: String else bad_request);

pub(crate) fn here(id: &str) -> String {
    format!("/settings/machines/{id}")
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = machine_id(cx)?.clone();
    let msg = query_params::<Msg>(cx)?.clone();
    if id == "new" {
        return Ok(view! {
            <main id="main" class="narrow">
                <a class="back" href="/settings">icon(name: "back") "Settings"</a>
                <div class="page-head"><h1>"New machine"</h1></div>
                notices(saved: msg.saved.clone(), error: msg.error.clone())
                <p class="secondary lead">"Add your espresso machine and its BLE token, so the hub and the app can talk to it."</p>
                <form class="form" method="post" action="/settings/add-machine">
                    <section class="card form">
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
                            ble_token_input(id: "m-token", required: false)
                            <span class="help">"From Apollo 2's lmtoken. Only the hub and the app get it; it changes only when the machine is paired again. Can be added later."</span>
                        </div>
                    </section>
                    <div class="actions">
                        <button class="pill main" type="submit">icon(name: "plus") "Add machine"</button>
                        <a class="pill" href="/settings#devices">icon(name: "close") "Cancel"</a>
                    </div>
                </form>
            </main>
        }
        .boxed());
    }
    let m = match p.machine(&id).await {
        Ok(m) => m,
        Err(_) => return Err(topcoat::router::error::not_found().into()),
    };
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
    // Care: the due state per kind, and the log.
    let care = p.care_state(&m).await?;
    let care_rows: Vec<(&'static str, &'static str, pull_service::CareDue)> =
        [("backflush", "Backflush", care.backflush.clone()), ("detergent", "Detergent backflush", care.detergent.clone())].into_iter().filter_map(|(k, l, d)| d.map(|d| (k, l, d))).collect();
    let care_log = p.care_log(&id, 20).await?;
    let unit = m.care_unit.clone();
    let now_local = {
        let t = pull_service::now();
        let (y, mo, d) = pull_domain::rules::civil_from_days(tz.day(t));
        let (h, mi) = tz.hm(t);
        format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}")
    };
    let pe = pull_service::pre_extraction_view(&m);
    let lm_err: Option<String> = pe.as_ref().and_then(|v| v["error"].as_str().map(str::to_owned));
    let mode = pe.as_ref().and_then(|v| v["mode"].as_str().map(str::to_owned));
    // The form's values and limits, as text.
    let at = |path: &str| pe.as_ref().and_then(|v| v.pointer(path)).and_then(|v| v.as_f64());
    let one = |path: &str| at(path).map(|f| format!("{f:.1}")).unwrap_or_default();
    let raw = |path: &str| at(path).map(|f| f.to_string()).unwrap_or_default();
    let (pb_in, pb_out, pi_out) = (one("/prebrew/in"), one("/prebrew/out"), one("/preinfusion/out"));
    let (pb_in_lo, pb_in_hi) = (raw("/limits/prebrew/in/0"), raw("/limits/prebrew/in/1"));
    let (pb_out_lo, pb_out_hi) = (raw("/limits/prebrew/out/0"), raw("/limits/prebrew/out/1"));
    let (pi_out_lo, pi_out_hi) = (raw("/limits/preinfusion/out/0"), raw("/limits/preinfusion/out/1"));
    let read_at = pe.as_ref().and_then(|v| v["at"].as_i64());
    let modes: Vec<String> = pe.as_ref().and_then(|v| v["modes"].as_array()).map(|a| a.iter().filter_map(|m| m.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    // Everything else La Marzocco reports (last read; the machine decides).
    let cv = pull_service::machine_cloud_view(&m).unwrap_or_default();
    let has_lm = m.lm_username.is_some();
    let has_view = cv.is_object();
    let offline = has_lm && (lm_err.as_deref() == Some("offline") || (has_view && cv["connected"] == false));
    let problem = lm_err.as_deref().filter(|c| *c != "offline").map(lm_message);
    let s_ = |p: &str| cv.pointer(p).and_then(|v| v.as_str()).map(str::to_owned);
    let f_ = |p: &str| cv.pointer(p).and_then(|v| v.as_f64());
    let i_ = |p: &str| cv.pointer(p).and_then(|v| v.as_i64());
    let b_ = |p: &str| cv.pointer(p).and_then(|v| v.as_bool());
    let on = s_("/status/mode").as_deref() == Some("BrewingMode");
    let status_text = match (offline, s_("/status/status").as_deref(), on) {
        (true, _, _) => "Off".to_owned(),
        (_, Some("StandBy"), _) | (_, _, false) => "Standby".to_owned(),
        (_, Some("PoweredOn"), true) => "On".to_owned(),
        (_, Some(st), true) => humanize(st),
        _ => "–".to_owned(),
    };
    let boiler = |status: Option<String>, ready: Option<i64>| -> String {
        match (status.as_deref(), ready) {
            (Some("Ready"), _) => "Ready".to_owned(),
            (Some(st), Some(t)) if t > pull_service::now() => format!("{} · ready around {}", humanize(st), crate::dates::clock_text(&tz, t)),
            (Some(st), _) => humanize(st),
            _ => "–".to_owned(),
        }
    };
    // Off, a boiler's last status means nothing; its target still does.
    let coffee_line = if offline { "Off".to_owned() } else { boiler(s_("/coffee_boiler/status"), i_("/coffee_boiler/ready_at")) };
    let steam_on = b_("/steam_boiler/enabled").unwrap_or(false);
    let steam_line = if steam_on && !offline { boiler(s_("/steam_boiler/status"), i_("/steam_boiler/ready_at")) } else { "Off".to_owned() };
    let coffee_target = f_("/coffee_boiler/target").map(|t| format!("{t:.1}")).unwrap_or_default();
    let (coffee_lo, coffee_hi, coffee_step) = (f_("/coffee_boiler/min").unwrap_or(80.0), f_("/coffee_boiler/max").unwrap_or(100.0), f_("/coffee_boiler/step").unwrap_or(0.1));
    let steam_level = s_("/steam_boiler/level").unwrap_or_default();
    let has_levels = cv.pointer("/steam_boiler/levels").is_some_and(|v| v.is_array());
    let ss = cv.pointer("/smart_standby").filter(|v| v.is_object()).cloned();
    let early = b_("/early_start/enabled");
    let wake = cv.pointer("/wake_ups").filter(|v| v.is_object()).cloned();
    let wakes: Vec<serde_json::Value> = wake.as_ref().and_then(|w| w["schedules"].as_array().cloned()).unwrap_or_default();
    let plumb = b_("/plumb_in/on");
    let bf_status = s_("/backflush/status");
    let bf_last = i_("/backflush/last_started_at");
    let firmware: Vec<(String, String)> = cv.pointer("/firmware").and_then(|v| v.as_array()).map(|a| a.iter().map(|f| (f["part"].as_str().unwrap_or("").to_owned(), f["version"].as_str().unwrap_or("").to_owned())).collect()).unwrap_or_default();
    let wifi = i_("/wifi_rssi");
    let coffees = i_("/counters/coffees");
    let flushes = i_("/counters/flushes");
    let last_coffee = i_("/status/last_coffee_at");
    let cv_at = i_("/at").or(read_at);
    let dim = if offline { "card stale" } else { "card" };
    Ok(view! {
        <main id="main" class="cols-page">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>(&m.name)</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())

            <div class="page-cols"><div class="col-a">

            if has_lm && has_view {
                <section class="card machine-now">
                    <div class="section-head">
                        <h2>icon(name: "machine") "On the machine"</h2>
                        <form method="post" action=(format!("{}/lm-refresh", here(&id)))><button class="pill small" type="submit">icon(name: "refresh") "Read again"</button></form>
                    </div>
                    if offline {
                        <p class="calm">"The " (&m.name) " is off. Its settings show when it's on." if let Some(t) = cv_at { " Last read " (seen(Some(t)).0.trim_start_matches("seen ").to_owned()) "." }</p>
                    } else if let Some(pmsg) = problem {
                        <div class="notice amber" role="alert">(pmsg)</div>
                    }
                    <div class=(if offline { "rows stale" } else { "rows" })>
                        <div class="r"><span class="l">"Status"</span><span>(&status_text)</span></div>
                        <div class="r"><span class="l">"Coffee boiler"</span><span>(&coffee_line) if !coffee_target.is_empty() { <span class="secondary">" · " (&coffee_target) " °C"</span> }</span></div>
                        <div class="r"><span class="l">"Steam boiler"</span><span>(&steam_line) if steam_on && !offline && !steam_level.is_empty() { <span class="secondary">" · " (level_label(&steam_level))</span> }</span></div>
                        if let Some(t) = last_coffee { <div class="r"><span class="l">"Last coffee"</span><span>crate::dates::when(d: crate::dates::Dated::at(&tz, t))</span></div> }
                    </div>
                    if !offline {
                        <form method="post" action=(format!("{}/power", here(&id))) class="lm-row">
                            if on {
                                <input type="hidden" name="on" value="false">
                                <button class="pill small" type="submit">icon(name: "power") "Switch to standby"</button>
                            } else {
                                <input type="hidden" name="on" value="true">
                                <button class="pill small main" type="submit">icon(name: "power") "Switch on"</button>
                            }
                        </form>
                    }
                </section>

                <section class=(dim)>
                    <div class="section-head"><h2>"Temperatures"</h2></div>
                    <form class="form" method="post" action=(format!("{}/coffee", here(&id)))>
                        <fieldset class="plain" disabled=(offline)>
                            <div class="field">
                                <label for="coffee-t">"Coffee boiler"</label>
                                <div class="inline-set">
                                    <div class="with-unit short"><input id="coffee-t" name="target" type="number" inputmode="decimal" step=(coffee_step.to_string()) min=(coffee_lo.to_string()) max=(coffee_hi.to_string()) value=(&coffee_target)><span class="u">"°C"</span></div>
                                    <button class="pill main" type="submit">icon(name: "check") "Set"</button>
                                </div>
                                <span class="help">(format!("{coffee_lo:.0}–{coffee_hi:.0} °C"))</span>
                            </div>
                        </fieldset>
                    </form>
                    if cv.pointer("/steam_boiler").is_some_and(|v| v.is_object()) {
                        <form class="form steam-form" method="post" action=(format!("{}/steam", here(&id)))>
                            <fieldset class="plain" disabled=(offline)>
                                <span class="label">"Steam boiler"</span>
                                <div class="steam-row">
                                    <fieldset class="seg-choice">
                                        <legend class="visually-hidden">"Steam boiler"</legend>
                                        <label><input type="radio" name="steam" value="false" checked=(!steam_on)><span>"Off"</span></label>
                                        <label><input type="radio" name="steam" value="true" checked=(steam_on)><span>"On"</span></label>
                                    </fieldset>
                                    if has_levels {
                                        <fieldset class="seg-choice">
                                            <legend class="visually-hidden">"Steam level"</legend>
                                            for l in ["Level1", "Level2", "Level3"] {
                                                <label><input type="radio" name="level" value=(l) checked=(steam_level == l)><span>(level_label(l))</span></label>
                                            }
                                        </fieldset>
                                    }
                                    <button class="pill main" type="submit">icon(name: "check") "Set"</button>
                                </div>
                            </fieldset>
                        </form>
                    }
                </section>
            }

            <section class=(if offline { "card stale" } else { "card" })>
                <div class="section-head"><h2>"Pre-brewing"</h2></div>
                if !has_lm {
                    <p class="secondary">"Pre-brewing, the boilers, standby and cleaning can be set through La Marzocco's cloud. Enter the login of the La Marzocco app: this server keeps it to talk to La Marzocco for the hub and the app, and never shows the password again."</p>
                    <form class="form" method="post" action=(format!("{}/lm-login", here(&id))) autocomplete="off">
                        <div class="field-row two">
                            <div class="field">
                                <label for="lm-user">"La Marzocco email"</label>
                                <input id="lm-user" name="username" type="email" required="" autocomplete="off" spellcheck="false">
                            </div>
                            <div class="field">
                                <label for="lm-pass">"Password"</label>
                                password_input(id: "lm-pass", name: "password", autocomplete: "new-password", min: None)
                            </div>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "link") "Connect"</button></div>
                    </form>
                } else if let Some(cur) = &mode {
                    <form class="form pre-form" method="post" action=(format!("{}/pre", here(&id)))>
                        <fieldset class="plain" disabled=(offline)>
                            <fieldset class="seg-choice">
                                <legend class="visually-hidden">"Mode"</legend>
                                for (val, label) in [("Disabled", "Off"), ("PreBrewing", "Pre-brew"), ("PreInfusion", "Pre-infuse")].into_iter().filter(|(v, _)| modes.is_empty() || modes.iter().any(|m| m == v)) {
                                    <label><input type="radio" name="mode" value=(val) checked=(cur == val)><span>(label)</span></label>
                                }
                            </fieldset>
                            <div class="pre-times" data-for="PreBrewing">
                                <div class="field-row two">
                                    <div class="field">
                                        <label for="pb-in">"Water on"</label>
                                        <div class="with-unit short"><input id="pb-in" name="pb_in" type="number" inputmode="decimal" step="0.1" min=(&pb_in_lo) max=(&pb_in_hi) value=(&pb_in)><span class="u">"s"</span></div>
                                    </div>
                                    <div class="field">
                                        <label for="pb-out">"Pause"</label>
                                        <div class="with-unit short"><input id="pb-out" name="pb_out" type="number" inputmode="decimal" step="0.1" min=(&pb_out_lo) max=(&pb_out_hi) value=(&pb_out)><span class="u">"s"</span></div>
                                    </div>
                                </div>
                                <span class="help">"The pump runs for the first time, stops for the second, then the shot goes on."</span>
                            </div>
                            <div class="pre-times" data-for="PreInfusion">
                                <div class="field">
                                    <label for="pi-out">"Pre-infusion"</label>
                                    <div class="with-unit short"><input id="pi-out" name="pi_out" type="number" inputmode="decimal" step="0.1" min=(&pi_out_lo) max=(&pi_out_hi) value=(&pi_out)><span class="u">"s"</span></div>
                                    <span class="help">"Line pressure soaks the puck this long before the pump starts."</span>
                                </div>
                            </div>
                            <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Set on the machine"</button></div>
                        </fieldset>
                    </form>
                } else if offline {
                    <p class="calm">"The " (&m.name) " is off. Pre-brewing shows when it's on."</p>
                } else {
                    <p class="secondary">"Not read yet."</p>
                }
                if has_lm && has_view {
                    if let Some(pl) = plumb {
                        <form class="toggle-row" method="post" action=(format!("{}/plumb", here(&id)))>
                            ask(q: (if pl { "Switch plumb-in off?" } else { "Switch plumb-in on?" }).to_string(), detail: (if pl { "The machine then draws from its water tank." } else { "Only if the machine is connected to a water line." }).to_string(), ok: (if pl { "Switch off" } else { "Switch on" }).to_string(), kind: "main")
                            <fieldset class="plain row" disabled=(offline)>
                                <span><b>"Plumbed in"</b> <span class="secondary">(if pl { " · yes" } else { " · no, water tank" })</span><br><span class="help">"Pre-infusion needs the water line."</span></span>
                                <input type="hidden" name="on" value=(if pl { "false" } else { "true" })>
                                <button class="pill small" type="submit">icon(name: "power") (if pl { "Switch off" } else { "Switch on" })</button>
                            </fieldset>
                        </form>
                    }
                }
            </section>

            if has_lm && has_view && (ss.is_some() || early.is_some() || wake.is_some()) {
                <section class=(dim)>
                    <div class="section-head"><h2>"Standby and schedule"</h2></div>
                    if let Some(ss) = &ss {
                        <form class="form" method="post" action=(format!("{}/standby", here(&id)))>
                            <fieldset class="plain" disabled=(offline)>
                                <label class="check"><input type="checkbox" name="enabled" value="true" checked=(ss["enabled"] == true)><span>"Go to standby on its own"</span></label>
                                <div class="field-row two">
                                    <div class="field">
                                        <label for="ss-min">"After"</label>
                                        <div class="with-unit short"><input id="ss-min" name="minutes" type="number" inputmode="numeric" step="1" min=(ss["min"].as_i64().unwrap_or(1).to_string()) max=(ss["max"].as_i64().unwrap_or(240).to_string()) value=(ss["minutes"].as_i64().map(|v| v.to_string()).unwrap_or_default())><span class="u">"min"</span></div>
                                    </div>
                                    <div class="field">
                                        <label for="ss-after">"Counted from"</label>
                                        <select id="ss-after" name="after">
                                            <option value="LastBrewing" selected=(ss["after"] == "LastBrewing")>"The last shot"</option>
                                            <option value="PowerOn" selected=(ss["after"] == "PowerOn")>"Switching on"</option>
                                        </select>
                                    </div>
                                </div>
                                <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save standby"</button></div>
                            </fieldset>
                        </form>
                    }
                    if let Some(e) = early {
                        <form class="toggle-row" method="post" action=(format!("{}/early-start", here(&id)))>
                            <fieldset class="plain row" disabled=(offline)>
                                <span><b>"Early start"</b> <span class="secondary">(if e { " · on" } else { " · off" })</span><br><span class="help">"Heats up ahead of a wake-up time so it's ready on the minute."</span></span>
                                <input type="hidden" name="on" value=(if e { "false" } else { "true" })>
                                <button class="pill small" type="submit">icon(name: "power") (if e { "Turn off" } else { "Turn on" })</button>
                            </fieldset>
                        </form>
                    }
                    if let Some(w) = &wake {
                        <div class="wake">
                            <span class="label">"Wake-up times"</span>
                            if wakes.is_empty() { <p class="secondary">"None. The machine wakes when you switch it on."</p> }
                            <ul class="list">
                                for sch in &wakes {
                                    <li class="wake-item">
                                        <span class="what"><span>(minute_label(sch["on_minute"].as_i64().unwrap_or(0))) "–" (minute_label(sch["off_minute"].as_i64().unwrap_or(0))) if sch["enabled"] == false { <span class="secondary">" · paused"</span> }</span>
                                            <span class="secondary">(days_label(&sch["days"])) if sch["steam"] == true { " · with steam" }</span></span>
                                        <form method="post" action=(format!("{}/wake-delete", here(&id)))>
                                            ask(q: "Delete this wake-up time?", detail: "It's deleted in La Marzocco's cloud and can't be restored from here.", ok: "Delete", kind: "danger")
                                            <input type="hidden" name="schedule" value=(sch["id"].as_str().unwrap_or("").to_owned())>
                                            <button class="icon-btn small danger" type="submit" aria-label="Delete" disabled=(offline)>icon(name: "trash")</button>
                                        </form>
                                    </li>
                                }
                            </ul>
                            if !offline {
                                <details class="add">
                                    <summary class="pill small">icon(name: "plus") "Add a wake-up time"</summary>
                                    <form class="form" method="post" action=(format!("{}/wake-add", here(&id)))>
                                        <div class="field-row two">
                                            <div class="field"><label for="w-on">"On at"</label><input id="w-on" name="on" type="time" required="" value="07:00"></div>
                                            <div class="field"><label for="w-off">"Off at"</label><input id="w-off" name="off" type="time" required="" value="09:00"></div>
                                        </div>
                                        <fieldset class="days">
                                            <legend class="label">"Days"</legend>
                                            for (d, short) in [("Monday", "Mon"), ("Tuesday", "Tue"), ("Wednesday", "Wed"), ("Thursday", "Thu"), ("Friday", "Fri"), ("Saturday", "Sat"), ("Sunday", "Sun")] {
                                                <label><input type="checkbox" name=(d) value="1" checked=(!matches!(d, "Saturday" | "Sunday"))><span>(short)</span></label>
                                            }
                                        </fieldset>
                                        if w["steam_supported"] == true {
                                            <label class="check"><input type="checkbox" name="steam" value="true"><span>"Steam boiler on too"</span></label>
                                        }
                                        <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add"</button></div>
                                    </form>
                                </details>
                            }
                        </div>
                    }
                </section>
            }

            </div><div class="col-b">
            <section class="card machine-id">
                <div class="section-head"><h2>icon(name: "machine") "Machine"</h2></div>
                <div class="rows">
                <div class="r"><span class="l">"Model"</span><span>(if m.model.is_empty() { "–" } else { &m.model })</span></div>
                <div class="r"><span class="l">"Serial"</span><span>(if m.serial.is_empty() { m.lm_serial.clone().unwrap_or_else(|| "–".into()) } else { m.serial.clone() })</span></div>
                <div class="r"><span class="l">"Hubs"</span><span>(if hubs.is_empty() { "None".to_owned() } else { hubs.join(", ") })</span></div>
                <div class="r"><span class="l">"Shots"</span><span>(m.shots)</span></div>
                if m.archived_at.is_some() { <div class="r"><span class="l">"Status"</span><span>"Archived: not offered for new shots"</span></div> }
                </div>
                if !m.note.is_empty() { <p class="note">(&m.note)</p> }
                <div class="button-row">
                    <a class="pill small" href=(format!("{}/edit", here(&id)))>icon(name: "edit") "Edit"</a>
                    <form method="post" action=(format!("{}/archive", here(&id)))>
                        if m.archived_at.is_some() {
                            <button class="pill small" type="submit" name="archived" value="0">icon(name: "unarchive") "Bring back"</button>
                        } else {
                            <button class="pill small" type="submit" name="archived" value="1">icon(name: "archive") "Archive"</button>
                        }
                    </form>
                    // Shots keep their machine: one with shots is archived, not deleted.
                    if m.shots == 0 {
                        <form method="post" action=(format!("{}/remove", here(&id)))>
                            ask(q: format!("Delete {}?", m.name), detail: "Its BLE token and La Marzocco login go with it.", ok: "Delete machine", kind: "danger")
                        <button class="pill small danger" type="submit">icon(name: "trash") "Delete"</button>
                    </form>
                    }
                </div>
            </section>
            <section class="card care">
                <div class="section-head"><h2>"Care"</h2><span class="secondary">"Counted in " (&unit)</span></div>
                if care_rows.is_empty() {
                    <p class="secondary">"No backflush interval set."</p>
                }
                for (kind, label, d) in &care_rows {
                    <div class="care-due">
                        <span class="what"><span>(*label)</span>
                            <span class=(if d.due { "due" } else { "secondary" })>(care_hint(d))</span>
                        </span>
                        <form method="post" action=(format!("{}/care-add", here(&id)))>
                            <input type="hidden" name="kind" value=(*kind)>
                            <button class="pill small" type="submit">icon(name: "check") "Done now"</button>
                        </form>
                    </div>
                }
                if has_lm && has_view && bf_status.is_some() {
                    <form class="toggle-row" method="post" action=(format!("{}/backflush", here(&id)))>
                        ask(q: "Start the backflush program now?", detail: "Put the blind basket with detergent in the group first.", ok: "Start backflush", kind: "main")
                        <fieldset class="plain row" disabled=(offline || !on)>
                            <span><b>"Backflush program"</b> <span class="secondary">" · " (humanize(bf_status.as_deref().unwrap_or("")))</span><br>
                                <span class="help">if let Some(t) = bf_last { "Last started " crate::dates::when(d: crate::dates::Dated::on(&tz, t).lower()) "." } else { "Not run from the cloud yet." }</span></span>
                            <button class="pill small" type="submit">icon(name: "play") "Start"</button>
                        </fieldset>
                    </form>
                }
                if !care_log.is_empty() {
                    <ul class="list care-log">
                        for e in &care_log {
                            <li class="row">
                                <span class="what">
                                    <span>(pull_domain::care::kind_label(&e.kind))</span>
                                    <span class="secondary">crate::dates::when(d: crate::dates::Dated::on(&tz, e.at)) " · " (care_source(e)) if let Some(c) = e.cycles { " · " (c) " cycles" } if !e.note.is_empty() { " · " (&e.note) }</span>
                                </span>
                                if e.source == "machine" && e.kind == "backflush" {
                                    <form method="post" action=(format!("{}/care-kind", here(&id)))>
                                        <input type="hidden" name="entry" value=(&e.id)>
                                        <input type="hidden" name="kind" value="detergent">
                                        <button class="pill small" type="submit" title="The machine's program ran with detergent">icon(name: "check") "Was detergent"</button>
                                    </form>
                                }
                                <form method="post" action=(format!("{}/care-delete", here(&id)))>
                                    <input type="hidden" name="entry" value=(&e.id)>
                                    <button class="icon-btn danger" type="submit" aria-label="Delete entry">icon(name: "trash")</button>
                                </form>
                            </li>
                        }
                    </ul>
                }
                <div class="button-row">
                <details class="add">
                    <summary class="pill small">icon(name: "plus") "Log care"</summary>
                    <form class="form" method="post" action=(format!("{}/care-add", here(&id)))>
                        <div class="field-row two">
                            <div class="field">
                                <label for="care-kind">"What"</label>
                                <select id="care-kind" name="kind">
                                    for (k, l) in pull_domain::care::KINDS { <option value=(k)>(l)</option> }
                                </select>
                            </div>
                            <div class="field">
                                <label for="care-at">"When"</label>
                                <input id="care-at" name="at" type="datetime-local" value=(&now_local) max=(&now_local)>
                            </div>
                        </div>
                        <div class="field">
                            <label for="care-note">"Note"</label>
                            <input id="care-note" name="note" maxlength="500" placeholder="New filter cartridge">
                        </div>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Log"</button></div>
                    </form>
                </details>
                <details class="add">
                    <summary class="pill small">icon(name: "settings") "Intervals"</summary>
                    <form class="form" method="post" action=(format!("{}/care-settings", here(&id)))>
                        <div class="field">
                            <label for="care-unit">"Count in"</label>
                            <select id="care-unit" name="unit">
                                <option value="shots" selected=(unit == "shots")>"Shots"</option>
                                <option value="days" selected=(unit == "days")>"Days"</option>
                            </select>
                        </div>
                        <div class="field-row two">
                            <div class="field">
                                <label for="care-bf">"Backflush every"</label>
                                <input id="care-bf" class="num-short" name="backflush_every" inputmode="numeric" value=(m.backflush_every.map(|v| v.to_string()).unwrap_or_default())>
                            </div>
                            <div class="field">
                                <label for="care-dt">"Detergent every"</label>
                                <input id="care-dt" class="num-short" name="detergent_every" inputmode="numeric" value=(m.detergent_every.map(|v| v.to_string()).unwrap_or_default())>
                            </div>
                        </div>
                        <span class="help">"Home defaults: 20 and 60 shots, or 7 and 21 days. Switching the unit with the numbers unchanged takes that unit's defaults. Empty: not tracked."</span>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                    </form>
                </details>
                </div>
            </section>


            if has_lm {
                <section class="card">
                    <div class="section-head"><h2>"La Marzocco account"</h2></div>
                    <div class="lm-status secondary">
                        match lm_err.as_deref() {
                            Some(code) if code != "offline" => { <span class="dot amber"></span> (lm_message(code)) }
                            _ if read_at.is_some() || cv_at.is_some() => { <span class="dot green"></span> "Connected as " (m.lm_username.clone().unwrap_or_default()) " · read " (seen(cv_at.or(read_at)).0.trim_start_matches("seen ").to_owned()) }
                            _ => { <span class="dot amber"></span> "Connected as " (m.lm_username.clone().unwrap_or_default()) " · not read yet" }
                        }
                    </div>
                    if lm_err.as_deref() == Some("policy") {
                        <form method="post" action=(format!("{}/lm-policy", here(&id))) class="lm-row">
                            ask(q: "Accept La Marzocco's privacy policy?", detail: "Only the required policy for this account. The optional profiling and marketing consents stay off.", ok: "Accept", kind: "main")
                            <button class="pill small main" type="submit">icon(name: "check") "Accept La Marzocco's privacy policy"</button>
                        </form>
                    }
                    <div class="button-row lm-row">
                        <details class="add">
                            <summary class="pill small">icon(name: "edit") "Change login"</summary>
                            <form class="form" method="post" action=(format!("{}/lm-login", here(&id))) autocomplete="off">
                                <div class="field-row two">
                                    <div class="field"><label for="lm-user2">"La Marzocco email"</label><input id="lm-user2" name="username" type="email" required="" value=(m.lm_username.clone().unwrap_or_default()) spellcheck="false"></div>
                                    <div class="field"><label for="lm-pass2">"Password"</label>password_input(id: "lm-pass2", name: "password", autocomplete: "new-password", min: None)</div>
                                </div>
                                <div class="actions"><button class="pill main" type="submit">icon(name: "link") "Connect"</button></div>
                            </form>
                        </details>
                        <form method="post" action=(format!("{}/lm-remove", here(&id)))>
                            ask(q: "Remove the La Marzocco login?", detail: "The hub and the app can't change machine settings through the cloud until it's added again.", ok: "Remove login", kind: "danger")
                            <button class="pill small danger" type="submit">icon(name: "trash") "Remove login"</button>
                        </form>
                    </div>
                </section>
            }

            <section class="card">
                <div class="section-head"><h2>icon(name: "key") "BLE token"</h2>
                    <span class="secondary">if let Some(at) = m.token_set_at.filter(|_| has_token) { <span class="dot green"></span> " Set " crate::dates::when(d: crate::dates::Dated::on(&tz, at).lower()) } else { <span class="dot amber"></span> " Not set" }</span>
                </div>
                <p class="secondary">"The hub and the PULL app use it to talk to the machine over Bluetooth. Get it with Apollo 2's lmtoken; it only changes when the machine is paired again."</p>
                <div class="button-row">
                <details class="add" open=(!has_token)>
                    <summary class="pill small">icon(name: if has_token { "edit" } else { "plus" }) (if has_token { "Replace token" } else { "Add token" })</summary>
                    <form class="form" method="post" action=(format!("{}/token", here(&id)))>
                        <div class="field">
                            <label for="ble_token">(if has_token { "New token" } else { "Token" })</label>
                            ble_token_input(id: "ble_token", required: true)
                            <span class="help">"Paste the 64 characters. It isn't shown again; the hub picks it up within seconds."</span>
                        </div>
                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save token"</button></div>
                    </form>
                </details>
                if has_token {
                    <form method="post" action=(format!("{}/clear-token", here(&id)))>
                        ask(q: "Remove the BLE token?", detail: "The hub and the app can't talk to the machine until it's added again.", ok: "Remove token", kind: "danger")
                        <button class="pill small danger" type="submit">icon(name: "trash") "Remove token"</button>
                    </form>
                }
                </div>
            </section>

            if has_lm && has_view && (!firmware.is_empty() || coffees.is_some()) {
                <section class="card">
                    <div class="section-head"><h2>"About the machine"</h2></div>
                    <div class="rows">
                    if let Some(c) = coffees { <div class="r"><span class="l">"Coffees"</span><span>(c) if let Some(f) = flushes { <span class="secondary">" · " (f) " flushes"</span> }</span></div> }
                    for (part, ver) in &firmware { <div class="r"><span class="l">(part) " firmware"</span><span>(ver)</span></div> }
                    if let Some(r) = wifi { <div class="r"><span class="l">"Wi-Fi signal"</span><span>(wifi_label(r))</span></div> }
                    </div>
                </section>
            }

            </div></div>
        </main>
    }
    .boxed())
}

/// "PoweredOn" → "Powered on".
fn humanize(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push(' ');
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    if out.is_empty() { "–".into() } else { out }
}

fn level_label(l: &str) -> String {
    l.strip_prefix("Level").map(|n| format!("Level {n}")).unwrap_or_else(|| l.to_owned())
}

fn minute_label(m: i64) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn days_label(days: &serde_json::Value) -> String {
    let all: Vec<&str> = days.as_array().map(|a| a.iter().filter_map(|d| d.as_str()).collect()).unwrap_or_default();
    match all.len() {
        7 => "Every day".into(),
        0 => "No days".into(),
        _ => all.iter().map(|d| &d[..3]).collect::<Vec<_>>().join(", "),
    }
}

fn wifi_label(rssi: i64) -> String {
    let q = match rssi {
        r if r >= -55 => "strong",
        r if r >= -67 => "good",
        r if r >= -75 => "fair",
        _ => "weak",
    };
    format!("{q} ({rssi} dBm)")
}

fn lm_message(code: &str) -> &'static str {
    match code {
        "signin" => "La Marzocco didn't accept the login. Change it below.",
        "policy" => "La Marzocco asks the account to accept its latest privacy policy.",
        "offline" => "The machine is off or not connected to La Marzocco's cloud.",
        _ => "Couldn't reach La Marzocco; it tries again in a few minutes.",
    }
}

#[derive(Deserialize)]
pub struct LmLoginForm {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
}

#[route(POST "./lm-login")]
pub async fn lm_login(cx: &Cx, Form(f): Form<LmLoginForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let p = pull(cx);
    Ok(match p.set_lm_login(&id, Some((&f.username, &f.password))).await {
        Err(e) => back(&here(&id), "error", &user_error(e)?),
        Ok(None) => back(&here(&id), "saved", "Connected to La Marzocco"),
        // Kept: the login is stored and read again every few minutes.
        Ok(Some(why)) => back(&here(&id), "error", &format!("Login saved, but reading the machine failed: {}", why.message())),
    })
}

#[route(POST "./lm-remove")]
pub async fn lm_remove(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    pull(cx).set_lm_login(&id, None).await?;
    Ok(back(&here(&id), "saved", "La Marzocco login removed"))
}

#[route(POST "./lm-refresh")]
pub async fn lm_refresh(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    pull(cx).forget_snapshot(&id);
    Ok(match pull(cx).refresh_machine(&id, true).await {
        Ok(_) => back(&here(&id), "saved", "Read from La Marzocco"),
        Err(e) => back(&here(&id), "error", &e.message()),
    })
}

#[route(POST "./lm-policy")]
pub async fn lm_policy(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    Ok(match pull(cx).accept_lm_policy(&id).await {
        Ok(()) => back(&here(&id), "saved", "Policy accepted"),
        Err(e) => back(&here(&id), "error", &e.message()),
    })
}

#[derive(Deserialize)]
pub struct PreForm {
    #[serde(default)]
    mode: String,
    #[serde(default)]
    pb_in: String,
    #[serde(default)]
    pb_out: String,
    #[serde(default)]
    pi_out: String,
}

/// The mode, and the times of that mode (the others aren't touched).
#[route(POST "./pre")]
pub async fn set_pre(cx: &Cx, Form(f): Form<PreForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let n = |s: &str| s.trim().replace(',', ".").parse::<f64>().ok();
    let mut change = pull_service::PreChange { mode: Some(f.mode.clone()), ..Default::default() };
    match f.mode.as_str() {
        "PreBrewing" => change.prebrew = Some(pull_service::PreInOut { seconds_in: n(&f.pb_in), seconds_out: n(&f.pb_out) }),
        "PreInfusion" => change.preinfusion = Some(pull_service::PreOutOnly { seconds_out: n(&f.pi_out) }),
        _ => {}
    }
    Ok(match pull(cx).set_pre_extraction(&id, &change).await {
        Ok(_) => back(&here(&id), "saved", "Set on the machine"),
        Err(e) => back(&here(&id), "error", &e.message()),
    })
}

/// A change through La Marzocco, answered on the page.
async fn apply(cx: &Cx, change: pull_service::MachineChange, done: &str) -> Result<SeeOther> {
    let id = machine_id(cx)?.clone();
    Ok(match pull(cx).set_machine_settings(&id, &change).await {
        Ok(_) => back(&here(&id), "saved", done),
        Err(e) => back(&here(&id), "error", &e.message()),
    })
}

#[derive(Deserialize)]
pub struct OnForm {
    #[serde(default)]
    on: String,
}

#[route(POST "./power")]
pub async fn set_power(cx: &Cx, Form(f): Form<OnForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let on = f.on == "true";
    apply(cx, pull_service::MachineChange { power: Some(on), ..Default::default() }, if on { "Switched on" } else { "Switched to standby" }).await
}

#[derive(Deserialize)]
pub struct CoffeeForm {
    #[serde(default)]
    target: String,
}

#[route(POST "./coffee")]
pub async fn set_coffee(cx: &Cx, Form(f): Form<CoffeeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let Ok(t) = f.target.trim().replace(',', ".").parse::<f64>() else {
        let id = machine_id(cx)?.clone();
        return Ok(back(&here(&id), "error", "Enter a temperature like 93.0."));
    };
    apply(cx, pull_service::MachineChange { coffee_target: Some(t), ..Default::default() }, "Coffee temperature set").await
}

#[derive(Deserialize)]
pub struct SteamForm {
    #[serde(default)]
    steam: String,
    #[serde(default)]
    level: String,
}

#[route(POST "./steam")]
pub async fn set_steam(cx: &Cx, Form(f): Form<SteamForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let cur = pull_service::machine_cloud_view(&pull(cx).machine(&id).await?).unwrap_or_default();
    let on = f.steam == "true";
    let mut c = pull_service::MachineChange::default();
    if cur.pointer("/steam_boiler/enabled").and_then(|v| v.as_bool()) != Some(on) {
        c.steam = Some(on);
    }
    if !f.level.is_empty() && cur.pointer("/steam_boiler/level").and_then(|v| v.as_str()) != Some(f.level.as_str()) {
        c.steam_level = Some(f.level);
    }
    if c.steam.is_none() && c.steam_level.is_none() {
        return Ok(back(&here(&id), "saved", "Nothing to change"));
    }
    apply(cx, c, "Steam set").await
}

#[derive(Deserialize)]
pub struct StandbyForm {
    #[serde(default)]
    enabled: String,
    #[serde(default)]
    minutes: String,
    #[serde(default)]
    after: String,
}

#[route(POST "./standby")]
pub async fn set_standby(cx: &Cx, Form(f): Form<StandbyForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let ss = pull_service::SmartStandby { enabled: Some(f.enabled == "true"), minutes: f.minutes.trim().parse().ok(), after: Some(f.after).filter(|a| !a.is_empty()) };
    apply(cx, pull_service::MachineChange { smart_standby: Some(ss), ..Default::default() }, "Standby saved").await
}

#[route(POST "./early-start")]
pub async fn set_early_start(cx: &Cx, Form(f): Form<OnForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let on = f.on == "true";
    apply(cx, pull_service::MachineChange { early_start: Some(on), ..Default::default() }, if on { "Early start on" } else { "Early start off" }).await
}

#[route(POST "./plumb")]
pub async fn set_plumb(cx: &Cx, Form(f): Form<OnForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let on = f.on == "true";
    apply(cx, pull_service::MachineChange { plumb_in: Some(on), ..Default::default() }, if on { "Plumb-in on" } else { "Plumb-in off" }).await
}

/// "Due · 52 shots since the last", "In 8 shots", as on the hub.
fn care_hint(d: &pull_service::CareDue) -> String {
    let n = |v: i64| format!("{v} {}", if v == 1 { d.unit.trim_end_matches('s').to_owned() } else { d.unit.clone() });
    if d.due {
        if d.last_at.is_some() { format!("Due · {} since the last", n(d.since)) } else { format!("Due · {} since tracking began", n(d.since)) }
    } else {
        format!("In {}", n(d.left))
    }
}

fn care_source(e: &pull_service::CareEntry) -> String {
    match e.source.as_str() {
        "hub" => e.device_name.clone().map(|n| format!("hub {n}")).unwrap_or_else(|| "hub".into()),
        "machine" => "the machine's program".into(),
        "app" => "the app".into(),
        _ => "by hand".into(),
    }
}

/// "2026-11-29T21:05" in the server's zone → unix s.
fn local_input(tz: &pull_domain::tz::Tz, v: &str) -> Option<i64> {
    let (d, t) = v.trim().split_once('T')?;
    let mut ymd = d.split('-').map(|x| x.parse::<i64>().ok());
    let (y, mo, dd) = (ymd.next()??, ymd.next()??, ymd.next()??);
    let (h, mi) = t.split_once(':')?;
    let local = pull_domain::rules::days_from_civil(y, mo, dd) * 86400 + h.parse::<i64>().ok()? * 3600 + mi.get(..2)?.parse::<i64>().ok()? * 60;
    Some(tz.local_to_unix(local))
}

#[derive(Deserialize)]
pub struct CareForm {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    at: String,
    #[serde(default)]
    note: String,
}

#[route(POST "./care-add")]
pub async fn care_add(cx: &Cx, Form(f): Form<CareForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let p = pull(cx);
    let tz = p.local_tz().await;
    let now = pull_service::now();
    let at = local_input(&tz, &f.at).unwrap_or(now).min(now);
    let c = pull_service::NewCare { id: None, machine_id: id.clone(), kind: f.kind.clone(), at, source: "web".into(), device_id: None, cycles: None, duration_s: None, note: f.note.clone() };
    Ok(match p.log_care(&c).await {
        Ok(_) => back(&here(&id), "saved", &format!("{} logged", pull_domain::care::kind_label(&f.kind))),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
    })
}

#[derive(Deserialize)]
pub struct CareEntryForm {
    entry: String,
    #[serde(default)]
    kind: String,
}

#[route(POST "./care-kind")]
pub async fn care_kind(cx: &Cx, Form(f): Form<CareEntryForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let p = pull(cx);
    let note = p.care_log(&id, 500).await?.into_iter().find(|e| e.id == f.entry).map(|e| e.note).unwrap_or_default();
    Ok(match p.edit_care(&id, &f.entry, &f.kind, &note).await {
        Ok(()) => back(&here(&id), "saved", "Changed"),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
    })
}

#[route(POST "./care-delete")]
pub async fn care_delete(cx: &Cx, Form(f): Form<CareEntryForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    Ok(match pull(cx).delete_care(&id, &f.entry).await {
        Ok(t) => crate::ui::undoable(&here(&id), &t),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
    })
}

#[derive(Deserialize)]
pub struct CareSettingsForm {
    #[serde(default)]
    unit: String,
    #[serde(default)]
    backflush_every: String,
    #[serde(default)]
    detergent_every: String,
}

#[route(POST "./care-settings")]
pub async fn care_settings(cx: &Cx, Form(f): Form<CareSettingsForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let p = pull(cx);
    let m = p.machine(&id).await?;
    let num = |s: &str| -> std::result::Result<Option<i64>, String> {
        let s = s.trim();
        if s.is_empty() { Ok(None) } else { s.parse().map(Some).map_err(|_| "An interval is a whole number.".to_owned()) }
    };
    let (mut bf, mut dt) = match (num(&f.backflush_every), num(&f.detergent_every)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return Ok(back(&here(&id), "error", &e)),
    };
    // A new unit with the old numbers untouched: that unit's defaults.
    if f.unit != m.care_unit && bf == m.backflush_every && dt == m.detergent_every {
        let (a, b) = pull_domain::care::defaults(&f.unit);
        bf = bf.map(|_| a);
        dt = dt.map(|_| b);
    }
    Ok(match p.set_care_settings(&id, &f.unit, bf, dt).await {
        Ok(()) => back(&here(&id), "saved", "Intervals saved"),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
    })
}

#[route(POST "./backflush")]
pub async fn run_backflush(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    Ok(match pull(cx).start_backflush(&id).await {
        Ok(_) => back(&here(&id), "saved", "Backflush started"),
        Err(e) => back(&here(&id), "error", &e.message()),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct WakeForm {
    #[serde(default, rename = "on")]
    on: String,
    #[serde(default, rename = "off")]
    off: String,
    #[serde(default, rename = "steam")]
    steam: String,
    #[serde(default)]
    monday: Option<String>,
    #[serde(default)]
    tuesday: Option<String>,
    #[serde(default)]
    wednesday: Option<String>,
    #[serde(default)]
    thursday: Option<String>,
    #[serde(default)]
    friday: Option<String>,
    #[serde(default)]
    saturday: Option<String>,
    #[serde(default)]
    sunday: Option<String>,
}

fn minutes(hm: &str) -> Option<i64> {
    let (h, m) = hm.split_once(':')?;
    Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
}

#[route(POST "./wake-add")]
pub async fn add_wake(cx: &Cx, Form(f): Form<WakeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let days: Vec<String> = [("Monday", &f.monday), ("Tuesday", &f.tuesday), ("Wednesday", &f.wednesday), ("Thursday", &f.thursday), ("Friday", &f.friday), ("Saturday", &f.saturday), ("Sunday", &f.sunday)]
        .into_iter()
        .filter(|(_, v)| v.is_some())
        .map(|(d, _)| d.to_owned())
        .collect();
    let (Some(on), Some(off)) = (minutes(&f.on), minutes(&f.off)) else {
        return Ok(back(&here(&id), "error", "Enter both times."));
    };
    let w = pull_service::WakeUp { on_minute: on, off_minute: off, steam: f.steam == "true", days };
    Ok(match pull(cx).add_wake_up(&id, &w).await {
        Ok(_) => back(&here(&id), "saved", "Wake-up time added"),
        Err(e) => back(&here(&id), "error", &e.message()),
    })
}

#[derive(Deserialize)]
pub struct ScheduleForm {
    #[serde(default)]
    schedule: String,
}

#[route(POST "./wake-delete")]
pub async fn delete_wake(cx: &Cx, Form(f): Form<ScheduleForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    Ok(match pull(cx).delete_wake_up(&id, &f.schedule).await {
        Ok(_) => back(&here(&id), "saved", "Wake-up time deleted"),
        Err(e) => back(&here(&id), "error", &e.message()),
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

#[route(POST "./remove")]
pub async fn remove(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    match pull(cx).delete_machine(&id).await {
        Ok(_) => Ok(back("/settings", "saved", "Machine deleted")),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct ArchiveForm {
    #[serde(default)]
    archived: String,
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<ArchiveForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let on = f.archived == "1";
    let input = pull_service::MachineInput { archived: Some(on), ..Default::default() };
    match pull(cx).update_machine(&id, &input).await {
        Ok(_) => Ok(back(&here(&id), "saved", if on { "Archived" } else { "Brought back" })),
        Err(e) => Ok(back(&here(&id), "error", &user_error(e)?)),
    }
}
