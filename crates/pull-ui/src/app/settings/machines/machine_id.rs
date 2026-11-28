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
    ui::{back, ble_token_input, date_label, guard, icon, notices, password_input, pull, seen, user_error},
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
                <div class="section-head"><h2>icon(name: "machine") "Pre-brewing"</h2></div>
                if m.lm_username.is_none() {
                    <p class="secondary">"Pre-brewing and pre-infusion are set through La Marzocco's cloud. Enter the login of the La Marzocco app: this server keeps it to talk to La Marzocco for the hub and the app, and never shows the password again."</p>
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
                        <div class="actions"><button class="pill main" type="submit">"Connect"</button></div>
                    </form>
                } else {
                    <div class="lm-status secondary">
                        match lm_err.as_deref() {
                            None if read_at.is_some() => { <span class="dot green"></span> "Connected as " (m.lm_username.clone().unwrap_or_default()) " · read " (seen(read_at).0.trim_start_matches("seen ").to_owned()) }
                            None => { <span class="dot amber"></span> "Connected as " (m.lm_username.clone().unwrap_or_default()) " · not read yet" }
                            Some(code) => { <span class="dot amber"></span> (lm_message(code)) }
                        }
                    </div>
                    if lm_err.as_deref() == Some("policy") {
                        <form method="post" action=(format!("{}/lm-policy", here(&id))) class="lm-row" data-confirm="Accept La Marzocco's latest privacy policy for this account? Only the required policy: the optional profiling and marketing consents stay off.">
                            <button class="pill small main" type="submit">"Accept La Marzocco's privacy policy"</button>
                        </form>
                    }
                    if let Some(cur) = &mode {
                        <form class="form pre-form" method="post" action=(format!("{}/pre", here(&id)))>
                            <fieldset class="seg-choice">
                                <legend class="visually-hidden">"Mode"</legend>
                                for (val, label) in [("PreBrewing", "Pre-brewing"), ("PreInfusion", "Pre-infusion"), ("Disabled", "Off")].into_iter().filter(|(v, _)| modes.is_empty() || modes.iter().any(|m| m == v)) {
                                    <label><input type="radio" name="mode" value=(val) checked=(cur == val)><span>(label)</span></label>
                                }
                            </fieldset>
                            <div class="pre-times" data-for="PreBrewing">
                                <div class="field-row two">
                                    <div class="field">
                                        <label for="pb-in">"Water on"</label>
                                        <div class="with-unit"><input id="pb-in" name="pb_in" type="number" inputmode="decimal" step="0.1" min=(&pb_in_lo) max=(&pb_in_hi) value=(&pb_in)><span class="u">"s"</span></div>
                                    </div>
                                    <div class="field">
                                        <label for="pb-out">"Pause"</label>
                                        <div class="with-unit"><input id="pb-out" name="pb_out" type="number" inputmode="decimal" step="0.1" min=(&pb_out_lo) max=(&pb_out_hi) value=(&pb_out)><span class="u">"s"</span></div>
                                    </div>
                                </div>
                                <span class="help">"The pump runs for the first time, stops for the second, then the shot goes on."</span>
                            </div>
                            <div class="pre-times" data-for="PreInfusion">
                                <div class="field">
                                    <label for="pi-out">"Pre-infusion"</label>
                                    <div class="with-unit"><input id="pi-out" name="pi_out" type="number" inputmode="decimal" step="0.1" min=(&pi_out_lo) max=(&pi_out_hi) value=(&pi_out)><span class="u">"s"</span></div>
                                    <span class="help">"Line pressure soaks the puck this long before the pump starts."</span>
                                </div>
                            </div>
                            <div class="actions"><button class="pill main" type="submit">"Set on the machine"</button></div>
                        </form>
                    }
                    <div class="lm-row">
                        <form method="post" action=(format!("{}/lm-refresh", here(&id)))><button class="pill small" type="submit">"Read again"</button></form>
                        <details class="add inline">
                            <summary class="pill small">"Change login"</summary>
                            <form class="form" method="post" action=(format!("{}/lm-login", here(&id))) autocomplete="off">
                                <div class="field-row two">
                                    <div class="field"><label for="lm-user2">"La Marzocco email"</label><input id="lm-user2" name="username" type="email" required="" value=(m.lm_username.clone().unwrap_or_default()) spellcheck="false"></div>
                                    <div class="field"><label for="lm-pass2">"Password"</label>password_input(id: "lm-pass2", name: "password", autocomplete: "new-password", min: None)</div>
                                </div>
                                <div class="actions"><button class="pill main" type="submit">"Connect"</button></div>
                            </form>
                        </details>
                        <form method="post" action=(format!("{}/lm-remove", here(&id))) data-confirm="Remove the La Marzocco login? The hub and the app can't change pre-brewing until it's added again.">
                            <button class="pill small" type="submit">"Remove login"</button>
                        </form>
                    </div>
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

fn lm_message(code: &str) -> &'static str {
    match code {
        "signin" => "La Marzocco didn't accept the login. Change it below.",
        "policy" => "La Marzocco asks the account to accept its latest privacy policy.",
        "offline" => "The machine isn't connected to La Marzocco's cloud right now.",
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
    Ok(match pull(cx).refresh_pre_extraction(&id).await {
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
