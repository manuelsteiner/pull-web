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
    let beans = p.beans_in_order(Some(false), &p.local_tz().await).await?;
    let current_archived_bean = s.bean_id.clone().filter(|id| !beans.iter().any(|b| b.row.id == *id));
    let msg = query_params::<Msg>(cx)?.clone();
    let rating = s.rating.unwrap_or(0);
    let tools = p.prep_tools().await?;
    let steps = s.prep();
    // Grinders offered: those in use, and an archived one this shot still has.
    let grinders: Vec<pull_store::Grinder> = p.grinders().await?.into_iter().filter(|g| g.archived_at.is_none() || s.grinder_id.as_deref() == Some(g.id.as_str())).collect();
    Ok(view! {
        <main id="main">
            <a class="back" href=(format!("/shots/{id}"))>icon(name: "back") "Shot"</a>
            <div class="page-head"><h1>"Edit shot"</h1></div>
            notices(saved: None, error: msg.error.clone())
            <form class="form" method="post" action=(format!("/shots/{id}/edit"))>
                <div class="editor">
                    <section class="card form">
                        <div class="field">
                            <label for="bean_id">"Bean"</label>
                            <select class="pick" id="bean_id" name="bean_id" data-search="Search beans">
                                if s.bean_id.is_none() {
                                    <option value="" selected=(true) disabled="">"Choose a bean"</option>
                                }
                                if let Some(id) = &current_archived_bean {
                                    <option value=(id) selected=(true) data-secondary=(s.roaster_name.as_deref().unwrap_or_default())>
                                        (s.bean_name.as_deref().unwrap_or("Bean")) " (finished)"
                                    </option>
                                }
                                for b in &beans {
                                    <option value=(&b.row.id) selected=(s.bean_id.as_deref() == Some(b.row.id.as_str()))
                                        data-secondary=(b.roaster_name.as_deref().unwrap_or_default())>(&b.row.name)</option>
                                }
                            </select>
                            <span class="help">"Changing the bean keeps the grind, prep, and any dose you entered."</span>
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
                        </div>
                        <div class="field">
                            <label for="grind">"Grind"</label>
                            <input id="grind" name="grind" maxlength="40" value=(&s.grind) placeholder="2.5" autocomplete="off">
                        </div>
                        crate::app::shots::grinder_field(grinders: grinders.clone(), selected: s.grinder_id.clone())
                    </section>
                    <section class="card form">
                        crate::app::shots::prep_fields(tools: tools.clone(), steps: steps.clone())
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
                            <textarea id="note" name="note" rows="5" maxlength="2000">(&s.note)</textarea>
                        </div>
                    </section>
                </div>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                    <a class="pill" href=(format!("/shots/{id}"))>icon(name: "close") "Cancel"</a>
                    <button class="pill danger push-end" type="submit" formaction=(format!("/shots/{id}/delete")) formnovalidate="">icon(name: "trash") "Delete"</button>
                </div>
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
    let bean = (!f.bean_id.is_empty() && cur.bean_id.as_deref() != Some(f.bean_id.as_str()))
        .then_some(Some(f.bean_id));
    let rating = f.rating.parse::<i64>().ok().filter(|r| *r > 0);
    let tools = p.prep_tools().await?;
    let prep = crate::app::shots::parse_prep(&f.rest, &tools);
    let cur_prep: Vec<pull_store::PrepEntry> = cur.prep().into_iter().map(|s| pull_store::PrepEntry { tool: s.tool_id, setting: s.setting }).collect();
    // Only what changed, so an untouched dose doesn't count as typed by hand.
    let edit = pull_store::BrewEdit {
        bean_id: bean,
        dose_dg: (dose != cur.dose_dg).then_some(dose),
        grind: (f.grind.trim() != cur.grind).then(|| f.grind.trim().to_owned()),
        rating: (rating != cur.rating).then_some(rating),
        note: (f.note != cur.note).then(|| f.note.clone()),
        yield_dg: (yield_dg != cur.yield_dg).then_some(yield_dg),
        prep: prep.filter(|p| *p != cur_prep),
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
