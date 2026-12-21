//! Add a brew by hand: Espresso (a shot, in `shot`) or Filter, and the
//! filter fields Add and Edit share.

pub mod shot;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        page, query_params, route,
    },
    view::{View, ViewExt, view},
};

use crate::{
    app::{Msg, beans::parse_tenths},
    ui::{back, guard, icon, notices, pull, tenths, user_error},
};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct NewQuery {
    /// espresso or filter; missing, the bean's roast type says, else the
    /// kind of the last brew.
    pub kind: Option<String>,
    pub bean: Option<String>,
    pub brewer: Option<String>,
}

/// Espresso · Filter at the top of Add a brew. Each kind has its own
/// fields, so switching loads the other form (keeping the bean).
#[topcoat::view::component]
pub async fn kind_switch(cx: &Cx, espresso: bool, bean: Option<String>) -> Result<impl View> {
    let b = bean.map(|b| format!("&bean={b}")).unwrap_or_default();
    let (to_espresso, to_filter) = (format!("/brews/new?kind=espresso{b}"), format!("/brews/new?kind=filter{b}"));
    Ok(view! {
        <nav class="seg kind-switch" aria-label="Kind of brew">
            <a href=(to_espresso) aria-current=(espresso.then_some("page"))>"Espresso"</a>
            <a href=(to_filter) aria-current=((!espresso).then_some("page"))>"Filter"</a>
        </nav>
    })
}

/// "3:22", "3:22.5" or "202" (seconds) → tenths of a second.
pub fn parse_clock(s: &str) -> std::result::Result<Option<i64>, String> {
    let s = s.trim().replace(',', ".");
    if s.is_empty() {
        return Ok(None);
    }
    let bad = || format!("'{s}' is not a time; write 3:20 or 200");
    let secs: f64 = match s.split_once(':') {
        Some((m, rest)) => {
            let m: f64 = m.parse().map_err(|_| bad())?;
            let r: f64 = rest.parse().map_err(|_| bad())?;
            if !(0.0..60.0).contains(&r) {
                return Err(bad());
            }
            m * 60.0 + r
        }
        None => s.parse().map_err(|_| bad())?,
    };
    if !(0.1..=3600.0).contains(&secs) {
        return Err("The time must be between 0:01 and 60:00.".into());
    }
    Ok(Some((secs * 10.0).round() as i64))
}

/// "3:22" for a form field.
pub fn clock_field(ds: i64) -> String {
    let s = (ds + 5) / 10;
    format!("{}:{:02}", s / 60, s % 60)
}

/// What the brew form starts with.
#[derive(Clone, Default)]
pub struct BrewValues {
    pub bean_id: Option<String>,
    pub brewer_id: Option<String>,
    pub method: Option<String>,
    pub dose_dg: Option<i64>,
    pub water_dg: Option<i64>,
    pub duration_ds: Option<i64>,
    pub water_temp_c: Option<f64>,
    pub yield_dg: Option<i64>,
    pub grind: String,
    pub grinder_id: Option<String>,
    pub recipe_id: Option<String>,
    pub recipe: String,
    pub kettle_id: Option<String>,
}

/// The brew's own fields: bean, brewer and method, the numbers, the grind,
/// the recipe. Prep, rating and note follow in the caller's second card.
#[topcoat::view::component]
pub async fn brew_fields(cx: &Cx, v: BrewValues, beans: Vec<pull_store::Bean>, brewers: Vec<pull_store::Brewer>, recipes: Vec<pull_store::Recipe>, grinders: Vec<pull_store::Grinder>, kettles: Vec<pull_store::Kettle>, bean_extra: Option<(String, String)>) -> Result<impl View> {
    let num = |d: Option<i64>| d.map(tenths).unwrap_or_default();
    let cues = pull_domain::brew::cues(&v.recipe);
    Ok(view! {
        <div class="field">
            <label for="bean_id">"Bean"</label>
            <select class="pick" id="bean_id" name="bean_id" data-search="Search beans">
                <option value="" selected=(v.bean_id.is_none())>"No bean"</option>
                if let Some((id, name)) = &bean_extra {
                    <option value=(id) selected=(true)>(name) " (finished)"</option>
                }
                for b in &beans {
                    <option value=(&b.row.id) selected=(v.bean_id.as_deref() == Some(b.row.id.as_str())) data-secondary=(b.roaster_name.clone().unwrap_or_default())>(&b.row.name)</option>
                }
            </select>
        </div>
        <div class="field-row two">
            <div class="field">
                <label for="brewer_id">"Brewer"</label>
                <select class="pick" id="brewer_id" name="brewer_id">
                    <option value="" selected=(v.brewer_id.is_none())>"No brewer"</option>
                    for w in &brewers {
                        <option value=(&w.id) selected=(v.brewer_id.as_deref() == Some(w.id.as_str())) data-secondary=(w.method().label()) data-method=(&w.method)>(&w.name)</option>
                    }
                </select>
            </div>
            <div class="field">
                <label for="method">"Method"</label>
                <select class="pick" id="method" name="method">
                    <option value="" selected=(v.method.is_none())>"The brewer's"</option>
                    for m in pull_domain::brew::Method::FILTER {
                        <option value=(m.as_str()) selected=(v.method.as_deref() == Some(m.as_str())) data-secondary=(m.examples())>(m.label())</option>
                    }
                </select>
            </div>
        </div>
        if brewers.is_empty() {
            <p class="help">"No brewers yet. " <a href="/settings/brewers">"Add your dripper, AeroPress…"</a></p>
        }
        <div class="field-row two">
            <div class="field">
                <label for="dose_g">"Dose"</label>
                <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" value=(num(v.dose_dg)) placeholder="15.0"><span class="u">"g in"</span></div>
            </div>
            <div class="field">
                <label for="water_g">"Water"</label>
                <div class="with-unit"><input id="water_g" name="water_g" inputmode="decimal" value=(num(v.water_dg)) placeholder="250"><span class="u">"g"</span></div>
            </div>
            <div class="field">
                <label for="time">"Time"</label>
                <div class="with-unit"><input id="time" name="time" inputmode="decimal" required="" value=(v.duration_ds.map(clock_field).unwrap_or_default()) placeholder="3:00"><span class="u">"m:ss"</span></div>
            </div>
            <div class="field">
                <label for="water_temp_c">"Water temperature"</label>
                <div class="with-unit"><input id="water_temp_c" name="water_temp_c" inputmode="decimal" value=(v.water_temp_c.map(|t| format!("{t:.0}")).unwrap_or_default()) placeholder="94"><span class="u">"°C"</span></div>
            </div>
            <div class="field">
                <label for="grind">"Grind"</label>
                <input id="grind" name="grind" maxlength="40" value=(&v.grind) placeholder="18" autocomplete="off">
            </div>
            <div class="field">
                <label for="yield_g">"In the cup"</label>
                <div class="with-unit"><input id="yield_g" name="yield_g" inputmode="decimal" value=(num(v.yield_dg)) placeholder="Optional"><span class="u">"g"</span></div>
            </div>
        </div>
        crate::app::brews::fields::grinder_field(grinders: grinders.clone(), selected: v.grinder_id.clone())
        if !kettles.is_empty() {
            <div class="field">
                <label for="kettle_id">"Kettle"</label>
                <select class="pick" id="kettle_id" name="kettle_id">
                    <option value="" selected=(v.kettle_id.is_none())>"No kettle"</option>
                    for k in &kettles {
                        <option value=(&k.id) selected=(v.kettle_id.as_deref() == Some(k.id.as_str())) data-secondary=(k.kind_label().unwrap_or("Plain kettle"))>(&k.name)</option>
                    }
                </select>
            </div>
        }
        <div class="field">
            <label for="recipe_id">"Recipe"</label>
            <select class="pick" id="recipe_id" name="recipe_id" data-recipe-for="brewer_id method">
                <option value="" selected=(v.recipe_id.is_none())>"No recipe"</option>
                for r in &recipes {
                    <option value=(&r.id) selected=(v.recipe_id.as_deref() == Some(r.id.as_str())) data-method=(&r.method)>(&r.name)</option>
                }
            </select>
            <span class="help">"Leave the text below empty to copy the recipe. " <a href="/settings/recipes">"Recipes"</a></span>
        </div>
        <div class="field">
            <label for="recipe">"Recipe as brewed"</label>
            <textarea id="recipe" name="recipe" rows="5" maxlength="4000" placeholder="0:00 to 45 g, bloom&#10;0:45 to 150 g, slow spiral&#10;1:30 to 250 g">(&v.recipe)</textarea>
            <span class="help">"One step per line. Start a line with a time, like 0:45 to 150 g, and the app calls it out while you brew."</span>
            <ol class="cue-list cue-preview" data-cues-for="recipe" aria-label="Cues">
                for c in &cues {
                    <li><span class="at">(clock_field(c.at_s * 10))</span><span>(&c.text)</span></li>
                }
            </ol>
        </div>
    })
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let q = query_params::<NewQuery>(cx)?.clone();
    let espresso = match q.kind.as_deref().and_then(pull_store::BrewMode::parse) {
        Some(pull_store::BrewMode::Shots) => true,
        Some(pull_store::BrewMode::Filter) => false,
        // A filter or espresso bag says which; else the kind of the last brew.
        _ => match q.bean.as_deref() {
            Some(b) if let Ok(bean) = p.bean(b).await && bean.row.roasting_type.as_deref().is_some_and(|t| t == "filter" || t == "espresso") => bean.row.roasting_type.as_deref() == Some("espresso"),
            _ => p.brews(&pull_store::BrewQuery { limit: 1, ..Default::default() }).await?.first().is_none_or(|b| b.is_shot()),
        },
    };
    if espresso {
        return Ok(shot::page(cx, q.bean.clone()).await?.boxed());
    }
    let tz = p.local_tz().await;
    let beans = p.beans_in_order(Some(false), &tz).await?;
    let active = |id: &String| beans.iter().any(|b| &b.row.id == id);
    // The requested bag, else the last filter brew's, else none: filter
    // bags aren't espresso's "first active bag".
    let last = p.brews(&pull_store::BrewQuery { mode: pull_store::BrewMode::Filter, limit: 1, ..Default::default() }).await?.into_iter().next();
    let bean = q.bean.clone().filter(active).or_else(|| last.as_ref().and_then(|s| s.bean_id.clone()).filter(active));
    let brewers: Vec<pull_store::Brewer> = p.brewers().await?.into_iter().filter(|w| w.archived_at.is_none()).collect();
    let brewer = q.brewer.clone().filter(|w| brewers.iter().any(|b| &b.id == w));
    let d = p.brew_defaults(bean.as_deref(), brewer.as_deref()).await?;
    let recipes: Vec<pull_store::Recipe> = p.recipes().await?.into_iter().filter(|r| r.archived_at.is_none()).collect();
    let grinders: Vec<pull_store::Grinder> = p.grinders().await?.into_iter().filter(|g| g.archived_at.is_none()).collect();
    let kettles: Vec<pull_store::Kettle> = p.kettles().await?.into_iter().filter(|k| k.archived_at.is_none()).collect();
    let kettle = p.kettle_for_new().await?;
    let tools = p.prep_tools().await?;
    let steps: Vec<pull_store::PrepStep> = d
        .prep
        .iter()
        .filter_map(|e| tools.iter().find(|t| t.id == e.tool).map(|t| pull_store::PrepStep { tool_id: t.id.clone(), name: t.name.clone(), setting: e.setting.clone() }))
        .collect();
    let v = BrewValues {
        bean_id: bean,
        brewer_id: brewer.or(d.brewer_id.clone()),
        method: if d.brewer_id.is_some() { None } else { d.method.clone() },
        dose_dg: d.dose_dg,
        water_dg: d.water_dg,
        duration_ds: None,
        water_temp_c: d.water_temp_c,
        yield_dg: None,
        grind: d.grind.clone(),
        grinder_id: d.grinder_id.clone(),
        recipe_id: d.recipe_id.clone(),
        recipe: String::new(),
        kettle_id: kettle,
    };
    let now = pull_service::now();
    let (y, m, dd) = pull_domain::rules::civil_from_days(tz.day(now));
    let (h, min) = tz.hm(now);
    Ok(view! {
        <main id="main" class="mode-brew">
            <a class="back" href="/brews">icon(name: "back") "Brews"</a>
            <div class="page-head"><h1>"Add a brew"</h1></div>
            kind_switch(espresso: false, bean: q.bean.clone())
            notices(saved: None, error: msg.error.clone())
            <form class="form" method="post" action="/brews/new">
                <div class="editor">
                    <section class="card form">
                        brew_fields(v: v.clone(), beans: beans.clone(), brewers: brewers.clone(), recipes: recipes.clone(), grinders: grinders.clone(), kettles: kettles.clone(), bean_extra: None)
                        <div class="field-row two">
                            <div class="field">
                                <label for="day">"Day"</label>
                                <input id="day" name="day" type="date" required="" value=(format!("{y:04}-{m:02}-{dd:02}"))>
                            </div>
                            <div class="field">
                                <label for="at">"Time of day"</label>
                                <input id="at" name="at" type="time" required="" value=(format!("{h:02}:{min:02}"))>
                            </div>
                        </div>
                    </section>
                    <section class="card form">
                        crate::app::brews::fields::prep_fields(tools: tools.clone(), steps: steps.clone(), filter: true)
                        crate::ui::rating_input(rating: 0)
                        <div class="field">
                            <label for="note">"Note"</label>
                            <textarea id="note" name="note" rows="5" maxlength="2000" placeholder="Bright, a touch coarser next time"></textarea>
                        </div>
                    </section>
                </div>
                <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add brew"</button><a class="pill" href="/brews">icon(name: "close") "Cancel"</a></div>
            </form>
        </main>
    }
    .boxed())
}

#[derive(Deserialize)]
pub struct BrewForm {
    #[serde(default)]
    pub bean_id: String,
    #[serde(default)]
    pub brewer_id: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub dose_g: String,
    #[serde(default)]
    pub water_g: String,
    #[serde(default)]
    pub time: String,
    #[serde(default)]
    pub water_temp_c: String,
    #[serde(default)]
    pub yield_g: String,
    #[serde(default)]
    pub grind: String,
    #[serde(default)]
    pub grinder_id: String,
    #[serde(default)]
    pub recipe_id: String,
    #[serde(default)]
    pub recipe: String,
    #[serde(default)]
    pub kettle_id: String,
    #[serde(default)]
    pub day: String,
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub rating: String,
    #[serde(default)]
    pub note: String,
    /// prep_tool_0, prep_setting_0, …
    #[serde(flatten)]
    pub rest: std::collections::HashMap<String, String>,
}

/// The numbers of a brew form, checked.
pub struct Parsed {
    pub dose_dg: Option<i64>,
    pub water_dg: Option<i64>,
    pub duration_ds: Option<i64>,
    pub water_temp_c: Option<f64>,
    pub yield_dg: Option<i64>,
}

pub fn parse_numbers(f: &BrewForm) -> std::result::Result<Parsed, String> {
    let temp = {
        let t = f.water_temp_c.trim().replace(',', ".");
        if t.is_empty() {
            None
        } else {
            let c: f64 = t.parse().map_err(|_| format!("'{t}' is not a temperature"))?;
            if !(0.0..=100.0).contains(&c) {
                return Err("The water temperature must be between 0 and 100 °C.".into());
            }
            Some((c * 10.0).round() / 10.0)
        }
    };
    Ok(Parsed { dose_dg: parse_tenths(&f.dose_g)?, water_dg: parse_tenths(&f.water_g)?, duration_ds: parse_clock(&f.time)?, water_temp_c: temp, yield_dg: parse_tenths(&f.yield_g)? })
}

fn some(s: &str) -> Option<String> {
    Some(s.trim().to_owned()).filter(|s| !s.is_empty())
}

#[route(POST)]
pub async fn create(cx: &Cx, Form(f): Form<BrewForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let here = "/brews/new?kind=filter";
    let n = match parse_numbers(&f) {
        Ok(n) => n,
        Err(e) => return Ok(back(here, "error", &e)),
    };
    let Some(duration_ds) = n.duration_ds else { return Ok(back(here, "error", "The time is missing.")) };
    if f.brewer_id.is_empty() && f.method.is_empty() {
        return Ok(back(here, "error", "Choose a brewer or a method."));
    }
    let tz = p.local_tz().await;
    let Some(started_at) = crate::app::brews::new::shot::local_to_unix(&tz, &f.day, &f.at) else { return Ok(back(here, "error", "That day or time isn't valid.")) };
    let tools = p.prep_tools().await?;
    let new = pull_store::NewFilterBrew {
        id: pull_domain::new_id(),
        method: some(&f.method),
        brewer_id: some(&f.brewer_id),
        kettle_id: Some(some(&f.kettle_id)),
        bean_id: some(&f.bean_id),
        started_at: Some(started_at),
        duration_ds,
        water_dg: n.water_dg,
        dose_dg: n.dose_dg,
        yield_dg: n.yield_dg,
        grinder_id: Some(some(&f.grinder_id)),
        grind: some(&f.grind),
        water_temp_c: n.water_temp_c,
        recipe_id: Some(some(&f.recipe_id)),
        recipe: some(&f.recipe),
        prep: crate::app::brews::fields::parse_prep(&f.rest, &tools),
        rating: f.rating.parse::<i64>().ok().filter(|r| *r > 0),
        note: Some(f.note.clone()),
        ..Default::default()
    };
    match p.add_filter_brew(&new).await {
        Ok((_, b)) => Ok(see_other(format!("/brews/{}?saved=Brew+added", b.id))),
        Err(e) => Ok(back(here, "error", &user_error(e)?)),
    }
}
