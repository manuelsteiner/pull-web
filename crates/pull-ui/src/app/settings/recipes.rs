//! Recipes: free text. A line that starts with a time is a cue the app
//! calls out while brewing; the rest are notes. Assistants fill them in
//! (MCP `save_recipe`); a brew keeps the text it was made with.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::{Msg, beans::parse_tenths},
    ui::{back, guard, icon, notices, pull, tenths, user_error},
};

const HERE: &str = "/settings/recipes";
const CUE_HINT: &str = "One step per line. Start a line with a time, like 0:45 to 150 g, slow spiral, and the app calls it out while you brew; \"to 150 g\" is the scale weight to reach. Other lines are notes.";

/// The fields of a recipe, on Add and on each recipe.
#[topcoat::view::component]
async fn recipe_fields(cx: &Cx, key: String, r: Option<pull_store::Recipe>) -> Result<impl View> {
    let r = r.unwrap_or_else(|| pull_store::Recipe { method: "pourover".into(), ..Default::default() });
    let num = |d: Option<i64>| d.map(tenths).unwrap_or_default();
    let cues = pull_domain::brew::cues(&r.text);
    Ok(view! {
        <div class="field-row two">
            <div class="field">
                <label for=(format!("n-{key}"))>"Name"</label>
                <input id=(format!("n-{key}")) name="name" required="" maxlength="80" value=(&r.name) placeholder="One-pour Origami">
            </div>
            <div class="field">
                <label for=(format!("m-{key}"))>"Method"</label>
                <select class="pick" id=(format!("m-{key}")) name="method">
                    for m in pull_domain::brew::Method::FILTER {
                        <option value=(m.as_str()) selected=(r.method == m.as_str()) data-secondary=(m.examples())>(m.label())</option>
                    }
                </select>
            </div>
            <div class="field">
                <label for=(format!("d-{key}"))>"Dose"</label>
                <div class="with-unit"><input id=(format!("d-{key}")) name="dose_g" inputmode="decimal" value=(num(r.dose_dg)) placeholder="15.0"><span class="u">"g"</span></div>
            </div>
            <div class="field">
                <label for=(format!("w-{key}"))>"Water"</label>
                <div class="with-unit"><input id=(format!("w-{key}")) name="water_g" inputmode="decimal" value=(num(r.water_dg)) placeholder="250"><span class="u">"g"</span></div>
            </div>
            <div class="field">
                <label for=(format!("t-{key}"))>"Water temperature"</label>
                <div class="with-unit"><input id=(format!("t-{key}")) name="water_temp_c" inputmode="decimal" value=(r.water_temp_c.map(|t| format!("{t:.0}")).unwrap_or_default()) placeholder="94"><span class="u">"°C"</span></div>
            </div>
            <div class="field">
                <label for=(format!("u-{key}"))>"From"</label>
                <input id=(format!("u-{key}")) name="source_url" type="url" maxlength="500" value=(r.source_url.clone().unwrap_or_default()) placeholder="https://">
            </div>
        </div>
        <div class="field">
            <label for=(format!("x-{key}"))>"Steps"</label>
            <textarea id=(format!("x-{key}")) name="text" rows="7" maxlength="4000" placeholder="0:00 to 45 g, bloom&#10;0:45 to 150 g, slow spiral&#10;1:30 to 250 g&#10;Swirl once, let it drain.">(&r.text)</textarea>
            <span class="help">(CUE_HINT)</span>
        </div>
        if !cues.is_empty() {
            <div class="field">
                <span class="label">"Cues"</span>
                <ol class="cue-list">
                    for c in &cues {
                        <li><span class="at">(crate::app::brews::new::clock_field(c.at_s * 10))</span><span>(&c.text)</span></li>
                    }
                </ol>
            </div>
        }
    })
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let recipes = p.recipes().await?;
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Recipes"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"Filter recipes as you'd write them down. Pick one for a brew and the app calls out its timed steps, scaled to your water. An assistant can fill these in for you."</p>
            if !recipes.is_empty() {
                <section class="card">
                    <ul class="list prep-tools">
                        for r in &recipes {
                            <li>
                                <details class="tool" data-sheet=(&r.name)>
                                    <summary>
                                        <span class="what">
                                            <span>(&r.name) <span class="muted">" · " (r.method().label())</span></span>
                                            <span class="secondary">
                                                if r.archived_at.is_some() { "Put away · " }
                                                if let (Some(d), Some(w)) = (r.dose_dg, r.water_dg) { (tenths(d)) " g to " (tenths(w).trim_end_matches(".0").to_owned()) " g · " }
                                                (format!("{} {}", r.brews, if r.brews == 1 { "brew" } else { "brews" }))
                                            </span>
                                        </span>
                                        icon(name: "edit")
                                    </summary>
                                    <form class="form" method="post" action="/settings/recipes/save">
                                        <input type="hidden" name="id" value=(&r.id)>
                                        recipe_fields(key: r.id.clone(), r: Some(r.clone()))
                                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                                    </form>
                                    <div class="actions">
                                        <form method="post" action="/settings/recipes/archive">
                                            <input type="hidden" name="id" value=(&r.id)>
                                            if r.archived_at.is_some() {
                                                <input type="hidden" name="archived" value="0">
                                                <button class="pill small" type="submit">icon(name: "unarchive") "Bring back"</button>
                                            } else {
                                                <input type="hidden" name="archived" value="1">
                                                <button class="pill small" type="submit">icon(name: "archive") "Put away"</button>
                                            }
                                        </form>
                                        <form method="post" action="/settings/recipes/delete">
                                            <input type="hidden" name="id" value=(&r.id)>
                                            <button class="pill small danger" type="submit">icon(name: "trash") "Delete"</button>
                                        </form>
                                    </div>
                                </details>
                            </li>
                        }
                    </ul>
                </section>
            }
            <details class="add new-item" data-sheet="New recipe">
                <summary class="pill">icon(name: "plus") "New recipe"</summary>
                <form class="form" method="post" action="/settings/recipes/add">
                    recipe_fields(key: "new".to_owned(), r: None)
                    <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add recipe"</button></div>
                </form>
            </details>
        </main>
    })
}

#[derive(Deserialize)]
pub struct RecipeForm {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    dose_g: String,
    #[serde(default)]
    water_g: String,
    #[serde(default)]
    water_temp_c: String,
    #[serde(default)]
    source_url: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    archived: String,
}

fn input(f: &RecipeForm) -> std::result::Result<pull_store::RecipeInput, String> {
    let t = f.water_temp_c.trim().replace(',', ".");
    let water_temp_c = if t.is_empty() { None } else { Some(t.parse::<f64>().map_err(|_| format!("'{t}' is not a temperature"))?) };
    Ok(pull_store::RecipeInput {
        name: f.name.trim().to_owned(),
        method: f.method.clone(),
        dose_dg: parse_tenths(&f.dose_g)?,
        water_dg: parse_tenths(&f.water_g)?,
        water_temp_c,
        text: f.text.clone(),
        source_url: Some(f.source_url.trim().to_owned()).filter(|u| !u.is_empty()),
    })
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<RecipeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let i = match input(&f) {
        Ok(i) => i,
        Err(e) => return Ok(back(HERE, "error", &e)),
    };
    Ok(match pull(cx).add_recipe(&i, None).await {
        Ok(r) => back(HERE, "saved", &format!("Added {}", r.name)),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<RecipeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let i = match input(&f) {
        Ok(i) => i,
        Err(e) => return Ok(back(HERE, "error", &e)),
    };
    Ok(match pull(cx).edit_recipe(&f.id, &i, None).await {
        Ok(r) => back(HERE, "saved", &format!("Saved {}", r.name)),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<RecipeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let away = f.archived == "1";
    Ok(match pull(cx).archive_recipe(&f.id, away, None).await {
        Ok(()) => back(HERE, "saved", if away { "Put away; brews keep their text" } else { "Brought back" }),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<RecipeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).delete_recipe(&f.id, None).await {
        Ok(t) => crate::ui::undoable(HERE, &t),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}
