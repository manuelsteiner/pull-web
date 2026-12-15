//! Brewers: the drippers, AeroPress, French press… a filter brew is made
//! with. Each has a method; the next brew with it carries over its dose,
//! water, grind, recipe and prep.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, guard, icon, notices, pull, user_error},
};

const HERE: &str = "/settings/brewers";

fn plural(n: i64) -> String {
    format!("{n} {}", if n == 1 { "brew" } else { "brews" })
}

/// The method select, on Add and on each brewer.
#[topcoat::view::component]
async fn method_select(cx: &Cx, id: String, selected: String) -> Result<impl View> {
    Ok(view! {
        <select class="pick" id=(&id) name="method">
            for m in pull_domain::brew::Method::FILTER {
                <option value=(m.as_str()) selected=(selected == m.as_str()) data-secondary=(m.examples())>(m.label())</option>
            }
        </select>
    })
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let brewers = p.brewers().await?;
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Brewers"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"What you brew filter coffee with. The next brew with a brewer starts from your last one with it: dose, water, grind, recipe and prep."</p>
            if !brewers.is_empty() {
                <section class="card">
                    <ul class="list prep-tools">
                        for w in &brewers {
                            <li>
                                <details class="tool" data-sheet=(&w.name)>
                                    <summary>
                                        <span class="what">
                                            <span>(&w.name) <span class="muted">" · " (w.method().label())</span></span>
                                            <span class="secondary">
                                                if w.archived_at.is_some() { "Put away · " }
                                                (plural(w.brews))
                                                if !w.note.is_empty() { " · " (&w.note) }
                                            </span>
                                        </span>
                                        icon(name: "edit")
                                    </summary>
                                    <form class="form" method="post" action="/settings/brewers/save">
                                        <input type="hidden" name="id" value=(&w.id)>
                                        <div class="field-row two">
                                            <div class="field">
                                                <label for=(format!("n-{}", w.id))>"Name"</label>
                                                <input id=(format!("n-{}", w.id)) name="name" required="" maxlength="60" value=(&w.name)>
                                            </div>
                                            <div class="field">
                                                <label for=(format!("m-{}", w.id))>"Method"</label>
                                                method_select(id: format!("m-{}", w.id), selected: w.method.clone())
                                            </div>
                                        </div>
                                        <div class="field">
                                            <label for=(format!("o-{}", w.id))>"Note"</label>
                                            <input id=(format!("o-{}", w.id)) name="note" maxlength="200" value=(&w.note)>
                                        </div>
                                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                                    </form>
                                    <div class="actions">
                                        <form method="post" action="/settings/brewers/archive">
                                            <input type="hidden" name="id" value=(&w.id)>
                                            if w.archived_at.is_some() {
                                                <input type="hidden" name="archived" value="0">
                                                <button class="pill small" type="submit">icon(name: "unarchive") "Bring back"</button>
                                            } else {
                                                <input type="hidden" name="archived" value="1">
                                                <button class="pill small" type="submit">icon(name: "archive") "Put away"</button>
                                            }
                                        </form>
                                        if w.brews == 0 {
                                            <form method="post" action="/settings/brewers/delete">
                                                <input type="hidden" name="id" value=(&w.id)>
                                                <button class="pill small danger" type="submit">icon(name: "trash") "Delete"</button>
                                            </form>
                                        }
                                    </div>
                                </details>
                            </li>
                        }
                    </ul>
                </section>
            }
            <details class="add new-item" data-sheet="New brewer">
                <summary class="pill">icon(name: "plus") "New brewer"</summary>
                <form class="form" method="post" action="/settings/brewers/add">
                    <div class="field-row two">
                        <div class="field">
                            <label for="w-name">"Name"</label>
                            <input id="w-name" name="name" required="" maxlength="60" placeholder="Origami">
                        </div>
                        <div class="field">
                            <label for="w-method">"Method"</label>
                            method_select(id: "w-method".to_owned(), selected: "pourover".to_owned())
                        </div>
                    </div>
                    <div class="field">
                        <label for="w-note">"Note"</label>
                        <input id="w-note" name="note" maxlength="200" placeholder="Size 2, with the wave papers">
                    </div>
                    <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add brewer"</button></div>
                </form>
            </details>
        </main>
    })
}

#[derive(Deserialize)]
pub struct BrewerForm {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    archived: String,
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).add_brewer(&f.name, &f.method, &f.note, None).await {
        Ok(w) => back(HERE, "saved", &format!("Added {}", w.name)),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).edit_brewer(&f.id, &f.name, &f.method, &f.note, None).await {
        Ok(w) => back(HERE, "saved", &format!("Saved {}", w.name)),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let away = f.archived == "1";
    Ok(match pull(cx).archive_brewer(&f.id, away, None).await {
        Ok(()) => back(HERE, "saved", if away { "Put away; its brews keep it" } else { "Brought back" }),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).delete_brewer(&f.id, None).await {
        Ok(t) => crate::ui::undoable(HERE, &t),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}
