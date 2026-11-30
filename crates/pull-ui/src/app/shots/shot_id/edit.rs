//! Edit a shot: bean, yield, dose, grind, puck prep, rating, note.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use super::shot_id;
use crate::{
    app::{Msg, beans::parse_tenths},
    ui::{DROP_OUTLINE, back, guard, icon, notices, pull, tenths, user_error},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = shot_id(cx)?.clone();
    let s = match p.shot(&id).await {
        Ok(s) if s.deleted_at.is_none() => s,
        _ => return Err(topcoat::router::error::not_found().into()),
    };
    let beans = p.beans(None).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let rating = s.rating.unwrap_or(0);
    let tools = p.prep_tools().await?;
    let steps = s.prep();
    // Grinders offered: those in use, and an archived one this shot still has.
    let grinders: Vec<pull_store::Grinder> = p.grinders().await?.into_iter().filter(|g| g.archived_at.is_none() || s.grinder_id.as_deref() == Some(g.id.as_str())).collect();
    // The shot's steps, then empty rows to add more ("Add step" adds rows
    // without a reload; without script, saving brings two new empty ones).
    let rows = (steps.len() + 2).max(3);
    let prep_rows: Vec<(usize, Option<pull_store::PrepStep>)> = (0..rows).map(|i| (i, steps.get(i).cloned())).collect();
    // Tools offered: those in use, and a put-away one this shot still has.
    let offered: Vec<pull_store::PrepTool> = tools.iter().filter(|t| t.archived_at.is_none() || steps.iter().any(|st| st.tool_id == t.id)).cloned().collect();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(format!("/shots/{id}"))>icon(name: "back") "Shot"</a>
            <div class="page-head"><h1>"Edit shot"</h1></div>
            notices(saved: None, error: msg.error.clone())
            <form class="card form" method="post" action=(format!("/shots/{id}/edit"))>
                <div class="field">
                    <label for="bean_id">"Bean"</label>
                    <select class="pick" id="bean_id" name="bean_id" data-search="Search beans">
                        <option value="">"No bean"</option>
                        for b in &beans {
                            <option value=(&b.row.id) selected=(s.bean_id.as_deref() == Some(b.row.id.as_str()))
                                data-secondary=(format!("{}{}", b.roaster_name.clone().unwrap_or_default(), if b.row.archived_at.is_some() { " · finished" } else { "" }))>(&b.row.name)</option>
                        }
                    </select>
                    <span class="help">"Changing the bean keeps a grind or dose you typed, and the prep."</span>
                </div>
                <div class="field-row">
                    <div class="field">
                        <label for="dose_g">"Dose"</label>
                        <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" value=(s.dose_dg.map(tenths).unwrap_or_default())><span class="u">"g in"</span></div>
                    </div>
                    <div class="field">
                        <label for="yield_g">"Yield"</label>
                        <div class="with-unit"><input id="yield_g" name="yield_g" inputmode="decimal" value=(s.yield_dg.map(tenths).unwrap_or_default())><span class="u">"g"</span></div>
                    </div>
                    <div class="field">
                        <label for="grind">"Grind"</label>
                        <input id="grind" name="grind" maxlength="40" value=(&s.grind) placeholder="2.5" autocomplete="off">
                    </div>
                </div>
                <div class="field">
                    <label for="grinder_id">"Grinder"</label>
                    <select id="grinder_id" name="grinder_id">
                        <option value="" selected=(s.grinder_id.is_none())>"No grinder"</option>
                        for g in &grinders {
                            <option value=(&g.id) selected=(s.grinder_id.as_deref() == Some(g.id.as_str()))>(&g.name)</option>
                        }
                    </select>
                    <span class="help">"The grind is the setting on this grinder. " <a href="/settings/grinders">"Grinders"</a></span>
                </div>
                <fieldset class="field prep-steps" aria-describedby="prep-help">
                    <legend class="label">"Puck prep"</legend>
                    if offered.is_empty() {
                        <span class="help">"No prep tools yet. " <a href="/settings/prep">"Add your distributor, WDT, tamp…"</a></span>
                    } else {
                        for (i, st) in &prep_rows {
                            <div class="prep-step">
                                <span class="n" aria-hidden="true">(i + 1) "."</span>
                                <select name=(format!("prep_tool_{i}")) aria-label=(format!("Step {}", i + 1))>
                                    <option value="">"–"</option>
                                    for t in &offered {
                                        <option value=(&t.id) selected=(st.as_ref().is_some_and(|x| x.tool_id == t.id))>(&t.name)</option>
                                    }
                                </select>
                                <input name=(format!("prep_setting_{i}")) maxlength="40" autocomplete="off" aria-label=(format!("Step {} setting", i + 1))
                                    value=(st.as_ref().map(|x| x.setting.clone()).unwrap_or_default()) placeholder="Setting">
                            </div>
                        }
                        <button class="pill small add-step" type="button" data-add-step="" hidden="">icon(name: "plus") "Add step"</button>
                        <span class="help" id="prep-help">"In order. An empty setting takes the tool's usual one. The next shots copy this prep. " <a href="/settings/prep">"Prep tools"</a></span>
                    }
                </fieldset>
                <div class="field">
                    <span class="label" id="rating-label">"Rating"</span>
                    <fieldset class="rating" role="radiogroup" aria-labelledby="rating-label" data-rating=(rating)>
                        <input type="radio" name="rating" value="0" id="r0" checked=(rating == 0) class="visually-hidden">
                        for i in 1..=5i64 {
                            <label class=(if i <= rating { "on" } else { "" }) for=(format!("r{i}"))>
                                <input type="radio" name="rating" value=(i) id=(format!("r{i}")) checked=(rating == i) aria-label=(format!("{i} of 5"))>
                                <svg viewBox="0 0 64 72" aria-hidden="true"><path d=(DROP_OUTLINE)></path></svg>
                            </label>
                        }
                    </fieldset>
                </div>
                <div class="field">
                    <label for="note">"Note"</label>
                    <textarea id="note" name="note" maxlength="2000">(&s.note)</textarea>
                </div>
                <div class="actions"><button class="pill main" type="submit">"Save"</button><a class="pill" href=(format!("/shots/{id}"))>"Cancel"</a></div>
            </form>
            <form class="danger-row" method="post" action=(format!("/shots/{id}/delete")) data-confirm="Delete this shot?">
                <button class="pill small danger" type="submit">icon(name: "trash") "Delete shot"</button>
            </form>
        </main>
    })
}

#[derive(Deserialize)]
pub struct ShotForm {
    #[serde(default)]
    bean_id: String,
    #[serde(default)]
    yield_g: String,
    #[serde(default)]
    dose_g: String,
    #[serde(default)]
    grind: String,
    #[serde(default)]
    rating: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    grinder_id: String,
    /// prep_tool_0, prep_setting_0, …
    #[serde(flatten)]
    rest: std::collections::HashMap<String, String>,
}

#[route(POST)]
pub async fn save(cx: &Cx, Form(f): Form<ShotForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = shot_id(cx)?.clone();
    let edit_here = format!("/shots/{id}/edit");
    let p = pull(cx);
    let cur = p.shot(&id).await?;
    let dose = match parse_tenths(&f.dose_g) {
        Ok(d) => d,
        Err(e) => return Ok(back(&edit_here, "error", &e)),
    };
    let yield_dg = match parse_tenths(&f.yield_g) {
        Ok(y) => y,
        Err(e) => return Ok(back(&edit_here, "error", &e)),
    };
    let bean = (!f.bean_id.is_empty()).then(|| f.bean_id.clone());
    let rating = f.rating.parse::<i64>().ok().filter(|r| *r > 0);
    // Rows with a tool, in order; an empty setting is the tool's usual one.
    let tools = p.prep_tools().await?;
    // Every row posted, in order (as many as there were).
    let mut idx: Vec<usize> = f.rest.keys().filter_map(|k| k.strip_prefix("prep_tool_")?.parse().ok()).collect();
    idx.sort_unstable();
    let prep: Vec<pull_store::PrepEntry> = idx
        .into_iter()
        .filter_map(|i| {
            let tool = f.rest.get(&format!("prep_tool_{i}")).map(|t| t.trim()).filter(|t| !t.is_empty())?;
            let typed = f.rest.get(&format!("prep_setting_{i}")).map(|v| v.trim().to_owned()).unwrap_or_default();
            let setting = if typed.is_empty() { tools.iter().find(|t| t.id == tool).map(|t| t.setting.clone()).unwrap_or_default() } else { typed };
            Some(pull_store::PrepEntry { tool: tool.to_owned(), setting })
        })
        .collect();
    let cur_prep: Vec<pull_store::PrepEntry> = cur.prep().into_iter().map(|s| pull_store::PrepEntry { tool: s.tool_id, setting: s.setting }).collect();
    // Only when the form showed prep rows (no tools: no rows, nothing to change).
    let prep_shown = f.rest.contains_key("prep_tool_0");
    // Only what changed, so an untouched dose doesn't count as typed by hand.
    let edit = pull_store::BrewEdit {
        bean_id: (bean != cur.bean_id).then_some(bean),
        dose_dg: (dose != cur.dose_dg).then_some(dose),
        grind: (f.grind.trim() != cur.grind).then(|| f.grind.trim().to_owned()),
        rating: (rating != cur.rating).then_some(rating),
        note: (f.note != cur.note).then(|| f.note.clone()),
        yield_dg: (yield_dg != cur.yield_dg).then_some(yield_dg),
        prep: (prep_shown && prep != cur_prep).then_some(prep),
        grinder_id: {
            let g = (!f.grinder_id.is_empty()).then(|| f.grinder_id.clone());
            (g != cur.grinder_id).then_some(g)
        },
    };
    match p.edit_shot(&id, &edit, None).await {
        Ok(_) => Ok(back(&format!("/shots/{id}"), "saved", "Saved")),
        Err(e) => Ok(back(&edit_here, "error", &user_error(e)?)),
    }
}
