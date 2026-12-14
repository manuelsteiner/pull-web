//! Shot history, grouped by day, newest first.

pub mod new;
pub mod shot_id;

use pull_store::ShotQuery;
use topcoat::{
    Result,
    context::Cx,
    router::{href, page, query_params},
    view::{View, view},
};

use crate::ui::{drop_icon, file_url, guard, icon, notices, pull, tenths};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct Filter {
    pub bean: Option<String>,
    pub before: Option<String>,
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let f = query_params::<Filter>(cx)?.clone();
    let tz = p.local_tz().await;
    let before = f.before.as_deref().and_then(|c| c.split_once(':')).and_then(|(w, id)| Some((w.parse().ok()?, id.to_owned())));
    let shots = p.shots(&ShotQuery { bean_id: f.bean.clone(), before, limit: 100 }).await?;
    let bean = match &f.bean {
        Some(b) => p.bean(b).await.ok(),
        None => None,
    };
    let beans = p.beans_in_order(None, &tz).await?;
    let today = tz.day(pull_service::now());
    // Group by local day.
    let mut days: Vec<(i64, Vec<pull_store::Brew>)> = Vec::new();
    for s in &shots {
        let d = tz.day(s.when());
        match days.last_mut() {
            Some((day, list)) if *day == d => list.push(s.clone()),
            _ => days.push((d, vec![s.clone()])),
        }
    }
    // Name the place only when the shots in view come from more than one.
    let many_sources = {
        let mut seen = std::collections::HashSet::new();
        for s in &shots {
            seen.insert(s.device_id.clone().or_else(|| s.source.clone().map(|x| format!("source:{x}"))));
        }
        seen.len() > 1
    };
    let next = (shots.len() == 100).then(|| shots.last().map(|s| format!("{}:{}", s.when(), s.id))).flatten();
    let msg = query_params::<crate::app::Msg>(cx)?.clone();
    // Bag pictures by bean id, for the cards.
    let pics: std::collections::HashMap<String, (String, String, bool)> = beans
        .iter()
        .filter_map(|b| match (&b.cutout_id, &b.cutout_sha, &b.cover_id, &b.cover_sha) {
            (Some(i), Some(s), _, _) => Some((b.row.id.clone(), (i.clone(), s.clone(), true))),
            (_, _, Some(i), Some(s)) => Some((b.row.id.clone(), (i.clone(), s.clone(), false))),
            _ => None,
        })
        .collect();
    let new_href = match &f.bean {
        Some(b) => format!("/shots/new?bean={b}"),
        None => "/shots/new".into(),
    };
    Ok(view! {
        <main id="main">
            <div class="page-head">
                <h1>"Shots"</h1>
                <div class="head-actions">
                    <form method="get" action=(href!(page)) class="filter">
                        <label class="visually-hidden" for="bean-filter">"Bean"</label>
                        <select class="pick" id="bean-filter" name="bean" data-autosubmit="" data-search="Search beans">
                            <option value="">"All beans"</option>
                            for b in &beans {
                                <option value=(&b.row.id) selected=(f.bean.as_deref() == Some(b.row.id.as_str())) data-secondary=(b.roaster_name.clone().unwrap_or_default())>(&b.row.name)</option>
                            }
                        </select>
                        <noscript><button class="pill small" type="submit">icon(name: "search") "Filter"</button></noscript>
                    </form>
                    <a class="pill main" href=(new_href) aria-label="Add a shot">icon(name: "plus") <span class="lbl">"Add shot"</span></a>
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if bean.is_some() {
                <p class="secondary sub"><a href=(href!(page))>"Show all beans"</a></p>
            }
            if shots.is_empty() {
                crate::ui::empty_state(art: crate::ui::EMPTY_CUP, title: "No shots yet", line: "Pull one on the machine, or log it with Add shot.")
            }
            <div id="shot-days">
            for (day, list) in &days {
                <section class="day" aria-labelledby=(format!("d{day}"))>
                    <h2 class="day-head" id=(format!("d{day}"))>
                        crate::dates::when(d: crate::dates::Dated::day(*day, today))
                        <span class="n">" · " (list.len()) (if list.len() == 1 { " shot" } else { " shots" })</span>
                    </h2>
                    <div class="card list-card shots">
                        for s in list {
                            <a class="row-item shot" href=(href!(shot_id::page, shot_id: s.id.clone())) data-menu=(format!("{} · {}", s.bean_name.clone().unwrap_or_else(|| "Shot".into()), crate::dates::clock_text(&tz, s.when())))>
                                <template>
                                    <a href=(format!("/shots/{}/edit", s.id))>icon(name: "edit") "Edit"</a>
                                    if let Some(b) = &s.bean_id {
                                        <a href=(format!("/beans/{b}"))>icon(name: "beans") "Open the bean"</a>
                                        <a href=(format!("/shots/new?bean={b}"))>icon(name: "plus") "Add a shot of this bean"</a>
                                    }
                                    <form method="post" action=(format!("/shots/{}/delete", s.id))>
                                        <button class="danger" type="submit">icon(name: "trash") "Delete"</button>
                                    </form>
                                </template>
                                <span class="thumb">
                                    if let Some((i, sha, cut)) = s.bean_id.as_ref().and_then(|b| pics.get(b)) {
                                        <img class=(if *cut { "cutout" } else { "photo" }) src=(file_url(i, sha, if *cut { "hub" } else { "thumb" })) alt="" loading="lazy">
                                    } else {
                                        drop_icon(class: "drop faint")
                                    }
                                </span>
                                <span class="lines">
                                    <span class="l1">(s.bean_name.clone().unwrap_or_else(|| "No bean".into()))</span>
                                    <span class="l2">crate::dates::when(d: crate::dates::Dated::clock(&tz, s.when()))
                                        if many_sources {
                                            if let Some(n) = &s.device_name { " · " (n) } else if s.source.is_none() { " · by hand" }
                                        }
                                    </span>
                                    <span class="l3 nums">(shot_figures(s))</span>
                                </span>
                                if let Some(r) = s.rating { <span class="end rating" role="img" aria-label=(format!("Rating {r} of 5"))>(r) "/5"</span> }
                            </a>
                        }
                    </div>
                </section>
            }
            </div>
            if let Some(n) = &next {
                <p class="more"><a class="pill" href=(format!("?before={}{}", n, f.bean.as_ref().map(|b| format!("&bean={b}")).unwrap_or_default()))>icon(name: "down") "Older shots"</a></p>
            }
        </main>
    })
}

/// "26.2 s · 39.8 g": time and yield, a missing yield left out. Ratio
/// and grind live on the shot's page.
fn shot_figures(s: &pull_store::Brew) -> String {
    match s.yield_dg {
        Some(y) => format!("{} s · {} g", tenths(s.duration_ds), tenths(y)),
        None => format!("{} s", tenths(s.duration_ds)),
    }
}

/// The grinder select, the same on Add a shot and Edit shot.
#[topcoat::view::component]
pub async fn grinder_field(cx: &Cx, grinders: Vec<pull_store::Grinder>, selected: Option<String>) -> Result<impl View> {
    Ok(view! {
        <div class="field">
            <label for="grinder_id">"Grinder"</label>
            <select class="pick" id="grinder_id" name="grinder_id">
                <option value="" selected=(selected.is_none())>"No grinder"</option>
                for g in &grinders {
                    <option value=(&g.id) selected=(selected.as_deref() == Some(g.id.as_str()))>(&g.name)</option>
                }
            </select>
            <span class="help">"The grind is the setting on this grinder. " <a href="/settings/grinders">"Grinders"</a></span>
        </div>
    })
}

/// The puck prep rows, the same on Add a shot and Edit shot: the steps,
/// then empty rows to add more ("Add step" adds rows without a reload).
#[topcoat::view::component]
pub async fn prep_fields(cx: &Cx, tools: Vec<pull_store::PrepTool>, steps: Vec<pull_store::PrepStep>) -> Result<impl View> {
    // The steps there are, and one empty row to add with (the script drops
    // it again when there are steps: "Add step" adds rows instead).
    let rows = steps.len() + 1;
    let prep_rows: Vec<(usize, Option<pull_store::PrepStep>)> = (0..rows).map(|i| (i, steps.get(i).cloned())).collect();
    // Tools offered: those in use, and a put-away one these steps still have.
    let offered: Vec<pull_store::PrepTool> = tools.into_iter().filter(|t| t.archived_at.is_none() || steps.iter().any(|st| st.tool_id == t.id)).collect();
    Ok(view! {
        <fieldset class="field prep-steps" aria-describedby="prep-help">
            <legend class="label">"Puck prep"</legend>
            if offered.is_empty() {
                <span class="help">"No prep tools yet. " <a href="/settings/prep">"Add your distributor, WDT, tamp…"</a></span>
            } else {
                <input type="hidden" name="prep_present" value="1">
                for (i, st) in &prep_rows {
                    <div class="prep-step">
                        <span class="n" aria-hidden="true">(i + 1) "."</span>
                        <label class="visually-hidden" for=(format!("prep-tool-{i}"))>(format!("Step {} tool", i + 1))</label>
                        <select class="pick" id=(format!("prep-tool-{i}")) name=(format!("prep_tool_{i}"))>
                            <option value="" data-native-only="" selected=(st.is_none())>(if st.is_some() { "Remove step" } else { "Choose a tool" })</option>
                            for t in &offered {
                                <option value=(&t.id) selected=(st.as_ref().is_some_and(|x| x.tool_id == t.id))>(&t.name)</option>
                            }
                        </select>
                        <input name=(format!("prep_setting_{i}")) maxlength="40" autocomplete="off" aria-label=(format!("Step {} setting", i + 1))
                            value=(st.as_ref().map(|x| x.setting.clone()).unwrap_or_default()) placeholder="Setting">
                        <button class="icon-btn small rm" type="button" data-rm-step="" hidden="" aria-label=(format!("Remove step {}", i + 1))>icon(name: "close")</button>
                    </div>
                }
                <button class="pill small add-step" type="button" data-add-step="" hidden="">icon(name: "plus") "Add step"</button>
                <span class="help" id="prep-help">"In order. An empty setting takes the tool's usual one. The next shots copy this prep. " <a href="/settings/prep">"Prep tools"</a></span>
            }
        </fieldset>
    })
}

/// The coffee boiler, the same on Add a shot and Edit shot: empty = not set.
#[topcoat::view::component]
pub async fn machine_fields(cx: &Cx, current: Option<f64>, target: Option<f64>) -> Result<impl View> {
    let v = |c: Option<f64>| c.map(|c| format!("{c:.1}")).unwrap_or_default();
    Ok(view! {
        <fieldset class="field machine-fields" aria-describedby="boiler-help">
            <legend class="label">"Machine"</legend>
            <div class="field-row two">
                <div class="field">
                    <label for="boiler_c">"Boiler"</label>
                    <div class="with-unit"><input id="boiler_c" name="boiler_c" inputmode="decimal" value=(v(current)) placeholder="92.5" autocomplete="off"><span class="u">"°C"</span></div>
                </div>
                <div class="field">
                    <label for="boiler_target_c">"Boiler target"</label>
                    <div class="with-unit"><input id="boiler_target_c" name="boiler_target_c" inputmode="decimal" value=(v(target)) placeholder="93.0" autocomplete="off"><span class="u">"°C"</span></div>
                </div>
            </div>
            <span class="help" id="boiler-help">"The coffee boiler when the shot started."</span>
        </fieldset>
    })
}

/// The two boiler inputs: each empty or 0–150 °C, rounded to 0.1.
pub fn parse_boiler(current: &str, target: &str) -> std::result::Result<Option<pull_domain::shot::Boiler>, String> {
    let one = |s: &str, what: &str| -> std::result::Result<Option<f64>, String> {
        let s = s.trim().replace(',', ".");
        if s.is_empty() {
            return Ok(None);
        }
        let c: f64 = s.parse().map_err(|_| format!("{what}: '{s}' is not a number"))?;
        if !(0.0..=pull_domain::shot::BOILER_EDIT_MAX_C).contains(&c) {
            return Err(format!("{what} must be between 0 and 150 °C."));
        }
        Ok(Some((c * 10.0).round() / 10.0))
    };
    let (c, t) = (one(current, "Boiler")?, one(target, "Boiler target")?);
    Ok((c.is_some() || t.is_some()).then_some((c, t)))
}

/// The prep rows posted, in order; an empty setting is the tool's usual one.
/// `None` when the form showed no rows (no tools). Rows may be numbered with
/// gaps (a step removed, one added): their order is the numbers' order.
pub fn parse_prep(rest: &std::collections::HashMap<String, String>, tools: &[pull_store::PrepTool]) -> Option<Vec<pull_store::PrepEntry>> {
    if !rest.contains_key("prep_present") && !rest.keys().any(|k| k.starts_with("prep_tool_")) {
        return None;
    }
    let mut idx: Vec<usize> = rest.keys().filter_map(|k| k.strip_prefix("prep_tool_")?.parse().ok()).collect();
    idx.sort_unstable();
    Some(
        idx.into_iter()
            .filter_map(|i| {
                let tool = rest.get(&format!("prep_tool_{i}")).map(|t| t.trim()).filter(|t| !t.is_empty())?;
                let typed = rest.get(&format!("prep_setting_{i}")).map(|v| v.trim().to_owned()).unwrap_or_default();
                let setting = if typed.is_empty() { tools.iter().find(|t| t.id == tool).map(|t| t.setting.clone()).unwrap_or_default() } else { typed };
                Some(pull_store::PrepEntry { tool: tool.to_owned(), setting })
            })
            .collect(),
    )
}
