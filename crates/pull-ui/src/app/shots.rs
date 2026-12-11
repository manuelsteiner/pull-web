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

use crate::ui::{drop_icon, drops, file_url, guard, icon, notices, pull, ratio, tenths};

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
                <div class="empty">
                    drop_icon(class: "drop faint")
                    <p>"No shots yet."</p>
                </div>
            }
            <div id="shot-days">
            for (day, list) in &days {
                <section class="day" aria-labelledby=(format!("d{day}"))>
                    <h2 class="day-head" id=(format!("d{day}"))>
                        <span>crate::dates::when(d: crate::dates::Dated::day(*day, today))</span>
                        <span class="secondary">(list.len()) (if list.len() == 1 { " shot" } else { " shots" })</span>
                    </h2>
                    <div class="shot-cards">
                        for s in list {
                            <a class="card shot" href=(href!(shot_id::page, shot_id: s.id.clone())) data-menu=(format!("{} · {}", s.bean_name.clone().unwrap_or_else(|| "Shot".into()), crate::dates::clock_text(&tz, s.when())))>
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
                                <div class="shot-top">
                                    <span class="thumb">
                                        if let Some((i, sha, cut)) = s.bean_id.as_ref().and_then(|b| pics.get(b)) {
                                            <img class=(if *cut { "cutout" } else { "photo" }) src=(file_url(i, sha, if *cut { "hub" } else { "thumb" })) alt="" loading="lazy">
                                        } else {
                                            drop_icon(class: "drop faint")
                                        }
                                    </span>
                                    <span class="who">
                                        <span class="name">(s.bean_name.clone().unwrap_or_else(|| "No bean".into()))</span>
                                        <span class="secondary">crate::dates::when(d: crate::dates::Dated::clock(&tz, s.when()))
                                            if let Some(n) = &s.device_name { " · " (n) } else if s.source.is_none() { " · by hand" }
                                        </span>
                                    </span>
                                    drops(rating: s.rating)
                                </div>
                                <div class="shot-stats">
                                    <span class="stat"><span class="label">"Yield"</span>
                                        if let Some(y) = s.yield_dg { <span class="num-unit"><span class="n">(tenths(y))</span><span class="unit">"g"</span></span> } else { <span class="n dim">"–"</span> }
                                    </span>
                                    <span class="stat"><span class="label">"Time"</span><span class="num-unit"><span class="n">(tenths(s.duration_ds))</span><span class="unit">"s"</span></span></span>
                                    <span class="stat"><span class="label">"Ratio"</span>
                                        if let Some(r) = ratio(s.yield_dg, s.dose_dg) { <span class="n">(r)</span> } else { <span class="n dim">"–"</span> }
                                    </span>
                                    <span class="stat"><span class="label">"Grind"</span>
                                        if s.grind.is_empty() { <span class="n dim">"–"</span> } else { <span class="n">(&s.grind)</span> }
                                    </span>
                                </div>
                                if !s.note.is_empty() {
                                    <p class="shot-note">(&s.note)</p>
                                }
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
