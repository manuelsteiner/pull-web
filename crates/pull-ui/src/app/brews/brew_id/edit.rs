//! Edit a brew: a filter brew here, a shot in `shot`.

pub mod shot;

use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, ViewExt, view},
};

use super::brew_id;
use crate::{
    app::{
        Msg,
        brews::new::{BrewForm, BrewValues, brew_fields, parse_numbers},
    },
    ui::{back, guard, icon, notices, pull, user_error},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = brew_id(cx)?.clone();
    let s = match p.brew(&id).await {
        Ok(s) if s.deleted_at.is_none() && s.is_shot() => return Ok(shot::page(cx, id).await?.boxed()),
        Ok(s) if s.deleted_at.is_none() => s,
        _ => return Err(topcoat::router::error::not_found().into()),
    };
    let msg = query_params::<Msg>(cx)?.clone();
    let beans = p.beans_in_order(Some(false), &p.local_tz().await).await?;
    let bean_extra = s.bean_id.clone().filter(|b| !beans.iter().any(|x| &x.row.id == b)).map(|b| (b, s.bean_name.clone().unwrap_or_else(|| "Bean".into())));
    // Put-away gear stays offered where this brew still has it.
    let brewers: Vec<pull_store::Brewer> = p.brewers().await?.into_iter().filter(|w| w.archived_at.is_none() || s.brewer_id.as_deref() == Some(w.id.as_str())).collect();
    let recipes: Vec<pull_store::Recipe> = p.recipes().await?.into_iter().filter(|r| r.archived_at.is_none() || s.recipe_id.as_deref() == Some(r.id.as_str())).collect();
    let grinders: Vec<pull_store::Grinder> = p.grinders().await?.into_iter().filter(|g| g.archived_at.is_none() || s.grinder_id.as_deref() == Some(g.id.as_str())).collect();
    let kettles: Vec<pull_store::Kettle> = p.kettles().await?.into_iter().filter(|k| k.archived_at.is_none() || s.kettle_id.as_deref() == Some(k.id.as_str())).collect();
    let tools = p.prep_tools().await?;
    let steps = s.prep();
    // The method shows as "the brewer's" when it is the brewer's.
    let brewer_method = brewers.iter().find(|w| s.brewer_id.as_deref() == Some(w.id.as_str())).map(|w| w.method.clone());
    let v = BrewValues {
        bean_id: s.bean_id.clone(),
        brewer_id: s.brewer_id.clone(),
        method: (brewer_method.as_deref() != Some(s.method.as_str())).then(|| s.method.clone()),
        dose_dg: s.dose_dg,
        water_dg: s.water_dg,
        duration_ds: Some(s.duration_ds),
        water_temp_c: s.water_temp_c,
        yield_dg: s.yield_dg,
        grind: s.grind.clone(),
        grinder_id: s.grinder_id.clone(),
        recipe_id: s.recipe_id.clone(),
        recipe: s.recipe.clone(),
        kettle_id: s.kettle_id.clone(),
    };
    Ok(view! {
        <main id="main" class="mode-brew">
            <a class="back" href=(format!("/brews/{id}"))>icon(name: "back") "Brew"</a>
            <div class="page-head"><h1>"Edit brew"</h1></div>
            notices(saved: None, error: msg.error.clone())
            <form class="form" method="post" action=(format!("/brews/{id}/edit"))>
                <div class="editor">
                    <section class="card form">
                        brew_fields(v: v.clone(), beans: beans.clone(), brewers: brewers.clone(), recipes: recipes.clone(), grinders: grinders.clone(), kettles: kettles.clone(), bean_extra: bean_extra.clone())
                    </section>
                    <section class="card form">
                        crate::app::brews::fields::prep_fields(tools: tools.clone(), steps: steps.clone(), filter: true)
                        crate::ui::rating_input(rating: s.rating.unwrap_or(0))
                        <div class="field">
                            <label for="note">"Note"</label>
                            <textarea id="note" name="note" rows="5" maxlength="2000">(&s.note)</textarea>
                        </div>
                    </section>
                </div>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                    <a class="pill" href=(format!("/brews/{id}"))>icon(name: "close") "Cancel"</a>
                    <button class="pill danger push-end" type="submit" formaction=(format!("/brews/{id}/delete")) formnovalidate="">icon(name: "trash") "Delete"</button>
                </div>
            </form>
        </main>
    }
    .boxed())
}

#[route(POST)]
pub async fn save(cx: &Cx, Form(f): Form<BrewForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = brew_id(cx)?.clone();
    let here = format!("/brews/{id}/edit");
    let p = pull(cx);
    let cur = p.filter_brew(&id).await?;
    let n = match parse_numbers(&f) {
        Ok(n) => n,
        Err(e) => return Ok(back(&here, "error", &e)),
    };
    let Some(duration_ds) = n.duration_ds else { return Ok(back(&here, "error", "The time is missing.")) };
    let opt = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
    let tools = p.prep_tools().await?;
    let prep = crate::app::brews::fields::parse_prep(&f.rest, &tools);
    let cur_prep: Vec<pull_store::PrepEntry> = cur.prep().into_iter().map(|s| pull_store::PrepEntry { tool: s.tool_id, setting: s.setting }).collect();
    let brewer = opt(&f.brewer_id);
    // "The brewer's" method: the (new) brewer's, else what the brew had.
    let method = match opt(&f.method) {
        Some(m) => Some(m),
        None => match &brewer {
            Some(w) => p.brewer(w).await.ok().map(|w| w.method),
            None => None,
        },
    };
    let recipe_id = opt(&f.recipe_id);
    let recipe_text = f.recipe.trim().to_owned();
    let rating = f.rating.parse::<i64>().ok().filter(|r| *r > 0);
    // Only what changed. A new recipe with the text left as it was copies
    // the new recipe's text.
    let recipe_changed = recipe_id != cur.recipe_id;
    let edit = pull_store::BrewEdit {
        bean_id: { let b = opt(&f.bean_id); (b != cur.bean_id).then_some(b) },
        dose_dg: (n.dose_dg != cur.dose_dg).then_some(n.dose_dg),
        grind: (f.grind.trim() != cur.grind).then(|| f.grind.trim().to_owned()),
        rating: (rating != cur.rating).then_some(rating),
        note: (f.note != cur.note).then(|| f.note.clone()),
        yield_dg: (n.yield_dg != cur.yield_dg).then_some(n.yield_dg),
        prep: prep.filter(|p| *p != cur_prep),
        grinder_id: { let g = opt(&f.grinder_id); (g != cur.grinder_id).then_some(g) },
        method: method.filter(|m| *m != cur.method),
        brewer_id: (brewer != cur.brewer_id).then_some(brewer),
        kettle_id: { let k = opt(&f.kettle_id); (k != cur.kettle_id).then_some(k) },
        water_dg: (n.water_dg != cur.water_dg).then_some(n.water_dg),
        water_temp_c: (n.water_temp_c != cur.water_temp_c).then_some(n.water_temp_c),
        recipe_id: recipe_changed.then_some(recipe_id),
        recipe: if recipe_text != cur.recipe.trim() { Some(recipe_text) } else { None },
        duration_ds: (duration_ds != cur.duration_ds).then_some(duration_ds),
        ..Default::default()
    };
    match p.edit_filter_brew(&id, &edit, None).await {
        Ok(_) => Ok(back(&format!("/brews/{id}"), "saved", "Saved")),
        Err(e) => Ok(back(&here, "error", &user_error(e)?)),
    }
}
