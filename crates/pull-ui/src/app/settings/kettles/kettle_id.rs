//! One kettle, or a new one (`new`). A smart kettle's page reads it live
//! (state, water, target; refreshed while open), switches it on and off,
//! sets its temperature and its own settings, as the Micra's page does.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::{Form, Json},
        error::SeeOther,
        module_param, page, query_params, route,
    },
    view::{View, ViewExt, view},
};

use super::{HERE, here, kettle_fields};
use crate::{
    app::Msg,
    ui::{ask, back, guard, icon, notices, pull, user_error},
};

module_param!(pub kettle_id: String else bad_request);

/// "64.2 °C", or a dash.
fn deg(t: Option<f64>) -> String {
    t.map(|t| format!("{t:.1} °C")).unwrap_or_else(|| "–".into())
}

fn dot(s: pull_service::KettleState) -> &'static str {
    use pull_service::KettleState::*;
    match s {
        Ready => "dot green",
        Heating => "dot amber",
        _ => "dot grey",
    }
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let id = kettle_id(cx)?.clone();
    let k = if id == "new" {
        None
    } else {
        match p.kettle(&id).await {
            Ok(x) => Some(x),
            Err(_) => return Err(topcoat::router::error::not_found().into()),
        }
    };
    let Some(k) = k else {
        return Ok(view! {
            <main id="main" class="narrow">
                <a class="back" href="/settings">icon(name: "back") "Settings"</a>
                <div class="page-head"><h1>"New kettle"</h1></div>
                notices(saved: msg.saved.clone(), error: msg.error.clone())
                <p class="secondary lead">"Every filter brew can say which kettle heated its water. A smart kettle also shows its temperature on the brew screen, takes the recipe's temperature, and heats when you tap Heat."</p>
                <form class="form" method="post" action=(format!("{HERE}/add"))>
                    <section class="card form">
                        kettle_fields(k: None)
                    </section>
                    <div class="actions">
                        <button class="pill main" type="submit">icon(name: "plus") "Add kettle"</button>
                        <a class="pill" href="/settings#devices">icon(name: "close") "Cancel"</a>
                    </div>
                </form>
            </main>
        }
        .boxed());
    };
    let smart = k.smart();
    let (status, settings) = if smart && k.archived_at.is_none() {
        let s = p.kettle_status(&id).await.ok();
        let online = s.as_ref().is_some_and(|s| s.state != pull_service::KettleState::Offline);
        let set = if online { p.kettle_settings(&id).await.ok() } else { None };
        (s, set)
    } else {
        (None, None)
    };
    let offline = status.as_ref().is_none_or(|s| s.state == pull_service::KettleState::Offline);
    let st = status.clone();
    let state = st.as_ref().map(|s| s.state);
    let on = matches!(state, Some(pull_service::KettleState::Heating | pull_service::KettleState::Ready));
    let target = st.as_ref().and_then(|s| s.pending_target_c.or(s.target_c));
    let target_val = target.map(|t| format!("{t:.1}")).unwrap_or_default();
    let set = settings.clone().unwrap_or_default();
    let kind_label = k.kind_label().unwrap_or("Plain kettle");
    let dim = if offline { "card stale" } else { "card" };
    Ok(view! {
        <main id="main" class="cols-page">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>(&k.name)</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())

            <div class="page-cols"><div class="col-a">

            if smart && k.archived_at.is_none() {
                <section class="card machine-now" data-kettle-live=(format!("{}/status", here(&id)))>
                    <div class="section-head">
                        <h2>icon(name: "kettle") "On the kettle"</h2>
                        <form method="post" action=(format!("{}/refresh", here(&id)))><button class="pill small" type="submit">icon(name: "refresh") "Read again"</button></form>
                    </div>
                    if offline {
                        <p class="calm" data-k="offline">"The " (&k.name) " doesn't answer at " (&k.address) ". Is it plugged in and on the Wi-Fi?"</p>
                    }
                    <div class=(if offline { "rows stale" } else { "rows" })>
                        <div class="r"><span class="l">"Status"</span><span><span class=(state.map(dot).unwrap_or("dot grey")) data-k="dot"></span><span data-k="state">(state.map(|s| s.label()).unwrap_or("–"))</span></span></div>
                        <div class="r"><span class="l">"Water"</span><span data-k="temp">(deg(st.as_ref().and_then(|s| s.temp_c)))</span></div>
                        <div class="r"><span class="l">"Target"</span><span data-k="target">(deg(st.as_ref().and_then(|s| s.target_c)))</span></div>
                    </div>
                    if !offline {
                        <form method="post" action=(format!("{}/power", here(&id))) class="lm-row">
                            if on {
                                <input type="hidden" name="on" value="false">
                                <button class="pill small" type="submit">icon(name: "power") "Switch off"</button>
                            } else {
                                <input type="hidden" name="on" value="true">
                                <button class="pill small main" type="submit">icon(name: "power") "Heat"</button>
                            }
                        </form>
                    }
                </section>

                <section class=(dim)>
                    <div class="section-head"><h2>"Temperature"</h2></div>
                    <form class="form" method="post" action=(format!("{}/target", here(&id)))>
                        <fieldset class="plain" disabled=(offline)>
                            <div class="field">
                                <label for="k-target">"Target"</label>
                                <div class="inline-set">
                                    <div class="with-unit short"><input id="k-target" name="target" type="number" inputmode="decimal" step="0.5" min="40" max="100" value=(&target_val)><span class="u">"°C"</span></div>
                                    <button class="pill main" type="submit">icon(name: "check") "Set"</button>
                                </div>
                                <span class="help">"40–100 °C in half degrees. The brew screen sets it from the recipe; you can always change it there."</span>
                            </div>
                        </fieldset>
                    </form>
                </section>

                <section class=(dim)>
                    <div class="section-head"><h2>"On the kettle's menu"</h2></div>
                    <form class="form" method="post" action=(format!("{}/settings", here(&id)))>
                        <fieldset class="plain" disabled=(settings.is_none())>
                            <div class="field-row two">
                                <div class="field">
                                    <label for="k-hold">"Hold"</label>
                                    <div class="with-unit short"><input id="k-hold" name="hold_min" type="number" inputmode="numeric" step="1" min="0" max="60" value=(set.hold_min.to_string())><span class="u">"min"</span></div>
                                    <span class="help">"How long it keeps the temperature; 0 is off."</span>
                                </div>
                                <div class="field">
                                    <label for="k-chime">"Chime"</label>
                                    <div class="with-unit short"><input id="k-chime" name="chime" type="number" inputmode="numeric" step="1" min="0" max="10" value=(set.chime.to_string())><span class="u">"of 10"</span></div>
                                    <span class="help">"0 is silent."</span>
                                </div>
                            </div>
                            <div class="field-row two">
                                <div class="field">
                                    <span class="label">"Pre-boil"</span>
                                    <fieldset class="seg-choice">
                                        <legend class="visually-hidden">"Pre-boil"</legend>
                                        <label><input type="radio" name="pre_boil" value="false" checked=(!set.pre_boil)><span>"Off"</span></label>
                                        <label><input type="radio" name="pre_boil" value="true" checked=(set.pre_boil)><span>"On"</span></label>
                                    </fieldset>
                                    <span class="help">"Boils first, then cools to the target."</span>
                                </div>
                                <div class="field">
                                    <span class="label">"Units"</span>
                                    <fieldset class="seg-choice">
                                        <legend class="visually-hidden">"Units"</legend>
                                        <label><input type="radio" name="celsius" value="true" checked=(set.celsius)><span>"°C"</span></label>
                                        <label><input type="radio" name="celsius" value="false" checked=(!set.celsius)><span>"°F"</span></label>
                                    </fieldset>
                                    <span class="help">"On the kettle's display."</span>
                                </div>
                            </div>
                            <div class="field">
                                <span class="label">"Clock"</span>
                                <fieldset class="seg-choice">
                                    <legend class="visually-hidden">"Clock"</legend>
                                    for (v, l) in [(0, "Off"), (1, "Digital"), (2, "Analog")] {
                                        <label><input type="radio" name="clock_mode" value=(v.to_string()) checked=(set.clock_mode == v)><span>(l)</span></label>
                                    }
                                </fieldset>
                            </div>
                            <div class="field">
                                <label for="k-alt">"Altitude"</label>
                                <div class="with-unit short"><input id="k-alt" name="altitude_m" type="number" inputmode="numeric" step="1" min="0" max="9999" value=(set.altitude_m.to_string())><span class="u">"m"</span></div>
                                <span class="help">"Where water boils lower, the kettle stops short of it."</span>
                            </div>
                            <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                        </fieldset>
                    </form>
                </section>
            } else if !smart {
                <section class="card">
                    <div class="section-head"><h2>icon(name: "kettle") "Plain kettle"</h2></div>
                    <p class="secondary">"Brews record that they used it; the temperature stays what you type. Give it a smart type and an address under Edit if it can be reached on your network."</p>
                </section>
            }

            </div><div class="col-b">
            <section class="card machine-id">
                <div class="section-head"><h2>icon(name: "kettle") "Kettle"</h2></div>
                <div class="rows">
                    <div class="r"><span class="l">"Type"</span><span>(kind_label)</span></div>
                    if smart { <div class="r"><span class="l">"Address"</span><span>(&k.address)</span></div> }
                    <div class="r"><span class="l">"Brews"</span><span>(k.brews.to_string())</span></div>
                    <div class="r"><span class="l">"Default"</span><span>(if k.default_for_new { "Yes, for new brews" } else { "No" })</span></div>
                    if k.archived_at.is_some() { <div class="r"><span class="l">"Status"</span><span>"Archived: not offered for new brews"</span></div> }
                </div>
                if !k.note.is_empty() { <p class="note">(&k.note)</p> }
                <div class="button-row">
                    <details class="add">
                        <summary class="pill small">icon(name: "edit") "Edit"</summary>
                        <form method="post" action=(format!("{HERE}/save")) class="form">
                            <input type="hidden" name="id" value=(&k.id)>
                            kettle_fields(k: Some(k.clone()))
                            <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                        </form>
                    </details>
                    if k.archived_at.is_none() {
                        <form method="post" action=(format!("{HERE}/default"))>
                            <input type="hidden" name="id" value=(&k.id)>
                            if k.default_for_new {
                                <button class="pill small" type="submit" name="default" value="0">icon(name: "close") "Remove as default"</button>
                            } else {
                                <button class="pill small" type="submit" name="default" value="1">icon(name: "check") "Make default"</button>
                            }
                        </form>
                    }
                    <form method="post" action=(format!("{HERE}/archive"))>
                        <input type="hidden" name="id" value=(&k.id)>
                        if k.archived_at.is_some() {
                            <button class="pill small" type="submit" name="archived" value="0">icon(name: "unarchive") "Bring back"</button>
                        } else {
                            <button class="pill small" type="submit" name="archived" value="1">icon(name: "archive") "Archive"</button>
                        }
                    </form>
                    // Brews keep their kettle: one with brews is archived, not deleted.
                    if k.brews == 0 {
                        <form method="post" action=(format!("{HERE}/delete"))>
                            <input type="hidden" name="id" value=(&k.id)>
                            ask(q: format!("Delete {}?", k.name), detail: "No brew uses it.", ok: "Delete kettle", kind: "danger")
                            <button class="pill small danger" type="submit">icon(name: "trash") "Delete"</button>
                        </form>
                    }
                </div>
            </section>
            </div></div>
        </main>
    }
    .boxed())
}

/// The live card's refresh (JSON, every couple of seconds while open).
#[route(POST "./status")]
pub async fn live_status(cx: &Cx, Json(_q): Json<serde_json::Value>) -> Result<Json<serde_json::Value>> {
    guard(cx).await?;
    let id = kettle_id(cx)?.clone();
    let s = pull(cx).kettle_status(&id).await?;
    Ok(Json(serde_json::json!({
        "state": s.state, "label": s.state.label(), "dot": dot(s.state),
        "temp": deg(s.temp_c), "target": deg(s.target_c),
    })))
}

/// Read again: a fresh read, with a banner like the Micra's.
#[route(POST "./refresh")]
pub async fn read_again(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = kettle_id(cx)?.clone();
    Ok(match pull(cx).kettle_status(&id).await {
        Ok(s) if s.state == pull_service::KettleState::Offline => back(&here(&id), "error", "The kettle doesn't answer"),
        Ok(_) => back(&here(&id), "saved", "Read from the kettle"),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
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
    let id = kettle_id(cx)?.clone();
    let on = f.on == "true";
    Ok(match pull(cx).kettle_power(&id, on).await {
        Ok(_) => back(&here(&id), "saved", if on { "Heating" } else { "Switched off" }),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
    })
}

#[derive(Deserialize)]
pub struct TargetForm {
    #[serde(default)]
    target: String,
}

#[route(POST "./target")]
pub async fn set_target(cx: &Cx, Form(f): Form<TargetForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = kettle_id(cx)?.clone();
    let Ok(t) = f.target.trim().replace(',', ".").parse::<f64>() else {
        return Ok(back(&here(&id), "error", "Enter a temperature like 93 or 92.5."));
    };
    Ok(match pull(cx).kettle_set_target(&id, t).await {
        Ok(s) if s.pending_target_c.is_some() => back(&here(&id), "saved", &format!("Set to {t:.1} °C; the kettle shows the half degree once it heats")),
        Ok(_) => back(&here(&id), "saved", &format!("Set to {t:.1} °C")),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
    })
}

#[derive(Deserialize)]
pub struct SettingsForm {
    #[serde(default)]
    hold_min: String,
    #[serde(default)]
    chime: String,
    #[serde(default)]
    pre_boil: String,
    #[serde(default)]
    altitude_m: String,
    #[serde(default)]
    celsius: String,
    #[serde(default)]
    clock_mode: String,
}

#[route(POST "./settings")]
pub async fn save_settings(cx: &Cx, Form(f): Form<SettingsForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = kettle_id(cx)?.clone();
    let p = pull(cx);
    let num = |s: &str| s.trim().parse::<i64>().ok();
    let cur = match p.kettle_settings(&id).await {
        Ok(c) => c,
        Err(e) => return Ok(back(&here(&id), "error", &user_error(e)?)),
    };
    // Only what changed goes to the kettle.
    let changed = |new: Option<i64>, old: i64| new.filter(|v| *v != old);
    let flag = |s: &str, old: bool| match s {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
    .filter(|v| *v != old);
    let patch = pull_service::KettleSettingsPatch {
        hold_min: changed(num(&f.hold_min), cur.hold_min),
        chime: changed(num(&f.chime), cur.chime),
        pre_boil: flag(&f.pre_boil, cur.pre_boil),
        altitude_m: changed(num(&f.altitude_m), cur.altitude_m),
        celsius: flag(&f.celsius, cur.celsius),
        clock_mode: changed(num(&f.clock_mode), cur.clock_mode),
    };
    Ok(match p.kettle_update_settings(&id, &patch).await {
        Ok(_) => back(&here(&id), "saved", "Saved on the kettle"),
        Err(e) => back(&here(&id), "error", &user_error(e)?),
    })
}
