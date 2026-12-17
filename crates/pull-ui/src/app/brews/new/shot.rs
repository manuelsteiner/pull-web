//! Add a shot by hand: for a shot pulled without the hub, or one it missed.
//! The espresso side of `/brews/new`; the form posts here.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, href, query_params, route},
    view::{View, view},
};

use crate::{
    app::{Msg, beans::parse_tenths},
    ui::{back, guard, icon, notices, pull, user_error},
};

pub async fn page(cx: &Cx, bean: Option<String>) -> Result<impl View> {
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let tz = p.local_tz().await;
    let beans = p.beans_in_order(Some(false), &tz).await?;
    // The requested active bag, then the last shot's active bag, then the first active bag.
    let last = p.shots(&pull_store::ShotQuery { bean_id: None, before: None, limit: 1 }).await?.into_iter().next();
    // Grinder and puck prep as a new shot gets them: the last shot's grinder
    // (else the default), the last shot's prep.
    let grinder = p.store().grinder_for_new("").await?;
    let grinders: Vec<pull_store::Grinder> = p.grinders().await?.into_iter().filter(|g| g.archived_at.is_none()).collect();
    // The machine a new shot gets: the last shot's, else the only one.
    let machine = p.store().machine_for_new(None, None).await?;
    let machines: Vec<pull_store::Machine> = p.machines().await?.into_iter().filter(|m| m.archived_at.is_none()).collect();
    let tools = p.prep_tools().await?;
    let steps = last.as_ref().map(|s| s.prep()).unwrap_or_default();
    let active = |id: &String| beans.iter().any(|b| &b.row.id == id);
    let pick = bean.clone().filter(active)
        .or_else(|| last.and_then(|s| s.bean_id).filter(active))
        .or_else(|| beans.first().map(|b| b.row.id.clone()));
    let now = pull_service::now();
    let (y, m, d) = pull_domain::rules::civil_from_days(tz.day(now));
    let (h, min) = tz.hm(now);
    Ok(view! {
        <main id="main">
            <a class="back" href="/brews">icon(name: "back") "Brews"</a>
            <div class="page-head"><h1>"Add a brew"</h1></div>
            super::kind_switch(espresso: true, bean: bean.clone())
            notices(saved: None, error: msg.error.clone())
            <form class="form" method="post" action=(href!(create))>
                <div class="editor">
                    <section class="card form">
                        <div class="field">
                            <label for="bean_id">"Bean"</label>
                            <select class="pick" id="bean_id" name="bean_id" data-search="Search beans">
                                if beans.is_empty() {
                                    <option value="" selected=(true) disabled="">"No active beans"</option>
                                }
                                for b in &beans {
                                    <option value=(&b.row.id) selected=(pick.as_deref() == Some(b.row.id.as_str())) data-secondary=(b.roaster_name.clone().unwrap_or_default())>(&b.row.name)</option>
                                }
                            </select>
                            if beans.is_empty() {
                                <a href="/beans/new">"Add a bag"</a>
                            }
                        </div>
                        <div class="field-row two">
                            <div class="field">
                                <label for="dose_g">"Dose"</label>
                                <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" placeholder="18.0"><span class="u">"g in"</span></div>
                            </div>
                            <div class="field">
                                <label for="yield_g">"Yield"</label>
                                <div class="with-unit"><input id="yield_g" name="yield_g" inputmode="decimal" placeholder="36.0" autofocus=""><span class="u">"g"</span></div>
                            </div>
                            <div class="field">
                                <label for="time_s">"Time"</label>
                                <div class="with-unit"><input id="time_s" name="time_s" inputmode="decimal" required="" placeholder="28"><span class="u">"s"</span></div>
                            </div>
                            <div class="field">
                                <label for="grind">"Grind"</label>
                                <input id="grind" name="grind" maxlength="40" placeholder="2.5" autocomplete="off">
                            </div>
                        </div>
                        <p class="help">"Leave dose blank to use the bag’s dose. Leave grind blank to use the last setting on this grinder."</p>
                        crate::app::brews::fields::grinder_field(grinders: grinders.clone(), selected: grinder.clone())
                        if !machines.is_empty() {
                            crate::app::brews::fields::machine_field(machines: machines.clone(), selected: machine.clone())
                        }
                        crate::app::brews::fields::machine_fields(current: None, target: None)
                        <div class="field-row two">
                            <div class="field">
                                <label for="day">"Day"</label>
                                <input id="day" name="day" type="date" required="" value=(format!("{y:04}-{m:02}-{d:02}"))>
                            </div>
                            <div class="field">
                                <label for="at">"Time of day"</label>
                                <input id="at" name="at" type="time" required="" value=(format!("{h:02}:{min:02}"))>
                            </div>
                        </div>
                    </section>
                    <section class="card form">
                        crate::app::brews::fields::prep_fields(tools: tools.clone(), steps: steps.clone())
                        crate::ui::rating_input(rating: 0)
                        <div class="field">
                            <label for="note">"Note"</label>
                            <textarea id="note" name="note" rows="5" maxlength="2000" placeholder="Sour, a touch finer next time"></textarea>
                        </div>
                    </section>
                </div>
                <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add brew"</button><a class="pill" href="/brews">icon(name: "close") "Cancel"</a></div>
            </form>
        </main>
    })
}

#[derive(Deserialize)]
pub struct NewShotForm {
    #[serde(default)]
    bean_id: String,
    #[serde(default)]
    yield_g: String,
    #[serde(default)]
    time_s: String,
    #[serde(default)]
    dose_g: String,
    #[serde(default)]
    grind: String,
    #[serde(default)]
    day: String,
    #[serde(default)]
    at: String,
    #[serde(default)]
    rating: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    grinder_id: String,
    /// Missing (no machines yet): left to the default.
    machine_id: Option<String>,
    #[serde(default)]
    boiler_c: String,
    #[serde(default)]
    boiler_target_c: String,
    /// prep_tool_0, prep_setting_0, …
    #[serde(flatten)]
    rest: std::collections::HashMap<String, String>,
}

/// "2026-11-26" + "08:14" in the owner's zone → Unix seconds.
pub(crate) fn local_to_unix(tz: &pull_domain::tz::Tz, day: &str, at: &str) -> Option<i64> {
    let mut d = day.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, dd) = (d.next()??, d.next()??, d.next()??);
    let (h, mi) = at.split_once(':')?;
    let (h, mi) = (h.parse::<i64>().ok()?, mi.get(..2)?.parse::<i64>().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&dd) || !(0..24).contains(&h) || !(0..60).contains(&mi) {
        return None;
    }
    let naive = pull_domain::rules::days_from_civil(y, m, dd) * 86400 + h * 3600 + mi * 60;
    let guess = naive - tz.offset_at(naive);
    Some(naive - tz.offset_at(guess))
}

#[route(POST)]
pub async fn create(cx: &Cx, Form(f): Form<NewShotForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let here = "/brews/new?kind=espresso";
    if f.bean_id.is_empty() {
        return Ok(back(here, "error", "Choose a bean."));
    }
    let tz = p.local_tz().await;
    let parse = |v: &str| parse_tenths(v);
    let (yield_dg, time_ds, dose_dg) = match (parse(&f.yield_g), parse(&f.time_s), parse(&f.dose_g)) {
        (Ok(y), Ok(t), Ok(d)) => (y, t, d),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Ok(back(here, "error", &e)),
    };
    let boiler = match crate::app::brews::fields::parse_boiler(&f.boiler_c, &f.boiler_target_c) {
        Ok(b) => b,
        Err(e) => return Ok(back(here, "error", &e)),
    };
    let Some(duration_ds) = time_ds else { return Ok(back(here, "error", "The time is missing.")) };
    let Some(started_at) = local_to_unix(&tz, &f.day, &f.at) else { return Ok(back(here, "error", "That day or time isn't valid.")) };
    let shot = pull_service::HandShot {
        bean_id: Some(f.bean_id),
        started_at,
        duration_ds,
        yield_dg,
        dose_dg,
        grind: Some(f.grind.trim().to_owned()),
        rating: f.rating.parse::<i64>().ok().filter(|r| *r > 0),
        note: f.note.clone(),
        machine_id: f.machine_id.clone().filter(|m| !m.is_empty()),
        boiler,
    };
    let s = match p.add_shot_by_hand(shot).await {
        Ok(s) => s,
        Err(e) => return Ok(back(here, "error", &user_error(e)?)),
    };
    // The grinder and prep as chosen on the form, where they differ from
    // what the new shot got by itself.
    let grinder = (!f.grinder_id.is_empty()).then(|| f.grinder_id.clone());
    let tools = p.prep_tools().await?;
    let prep = crate::app::brews::fields::parse_prep(&f.rest, &tools);
    let cur_prep: Vec<pull_store::PrepEntry> = s.prep().into_iter().map(|x| pull_store::PrepEntry { tool: x.tool_id, setting: x.setting }).collect();
    // "No machine" picked: the default the shot got goes again.
    let machine = f.machine_id.as_ref().map(|m| (!m.is_empty()).then(|| m.clone()));
    let edit = pull_store::BrewEdit {
        grinder_id: (grinder != s.grinder_id).then_some(grinder),
        machine_id: machine.filter(|m| *m != s.machine_id),
        prep: prep.filter(|p| *p != cur_prep),
        ..Default::default()
    };
    if (edit.grinder_id.is_some() || edit.machine_id.is_some() || edit.prep.is_some())
        && let Err(e) = p.edit_shot(&s.id, &edit, None).await
    {
        return Ok(back(&format!("/brews/{}/edit", s.id), "error", &user_error(e)?));
    }
    Ok(see_other(format!("/brews/{}?saved=Shot+added", s.id)))
}
