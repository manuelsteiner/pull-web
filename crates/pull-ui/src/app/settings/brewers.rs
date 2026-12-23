//! Brewers: the drippers, AeroPress, French press… a filter brew is made
//! with. Each has a method; the next brew with it carries over its dose,
//! water, grind, recipe and prep.

pub mod brewer_id;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, guard, icon, notices, picture, picture_field, pull, user_error},
};

pub(crate) const HERE: &str = "/settings/brewers";

pub(crate) fn plural(n: i64) -> String {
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

/// A brewer's fields, on its page and on New brewer.
#[topcoat::view::component]
pub(crate) async fn brewer_fields(cx: &Cx, w: Option<pull_store::Brewer>) -> Result<impl View> {
    let chosen = w.as_ref().and_then(|w| w.picture.clone());
    let auto = w.as_ref().map_or("dripper", |w| pull_store::Brewer { picture: None, ..w.clone() }.picture_shown());
    let (name, method, note) = w.map(|w| (w.name, w.method, w.note)).unwrap_or_else(|| (String::new(), "pourover".into(), String::new()));
    Ok(view! {
        <div class="field-row two">
            <div class="field">
                <label for="w-name">"Name"</label>
                <input id="w-name" name="name" required="" maxlength="60" value=(&name) placeholder="Origami">
            </div>
            <div class="field">
                <label for="w-method">"Method"</label>
                method_select(id: "w-method".to_owned(), selected: method.clone())
            </div>
        </div>
        <div class="field">
            <label for="w-note">"Note"</label>
            <input id="w-note" name="note" maxlength="200" value=(&note) placeholder="Size 2, with the wave papers">
        </div>
        picture_field(kind: pull_domain::pictures::Kind::Brewer, chosen: chosen, auto: auto, from: "w-name", method: Some("w-method"))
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
                                <a class="tool" href=(format!("{HERE}/{}", w.id))>
                                    picture(key: w.picture_shown(), class: "row")
                                    <span class="what">
                                        <span>(&w.name) <span class="muted">" · " (w.method().label())</span></span>
                                        <span class="secondary">
                                            if w.archived_at.is_some() { "Archived · " }
                                            (plural(w.brews))
                                            if !w.note.is_empty() { " · " (&w.note) }
                                        </span>
                                    </span>
                                    icon(name: "edit")
                                </a>
                            </li>
                        }
                    </ul>
                </section>
            }
            <div class="actions"><a class="pill" href=(format!("{HERE}/new"))>icon(name: "plus") "New brewer"</a></div>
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
    #[serde(default)]
    picture: String,
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).add_brewer(&f.name, &f.method, &f.note, None).await {
        Ok(w) => match pull(cx).set_picture(pull_domain::pictures::Kind::Brewer, &w.id, &f.picture, None).await {
            Ok(()) => back(HERE, "saved", &format!("Added {}", w.name)),
            Err(e) => back(&format!("{HERE}/{}", w.id), "error", &user_error(e)?),
        },
        Err(e) => back(&format!("{HERE}/new"), "error", &user_error(e)?),
    })
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).edit_brewer(&f.id, &f.name, &f.method, &f.note, None).await {
        Ok(w) => match pull(cx).set_picture(pull_domain::pictures::Kind::Brewer, &w.id, &f.picture, None).await {
            Ok(()) => back(HERE, "saved", &format!("Saved {}", w.name)),
            Err(e) => back(&format!("{HERE}/{}", w.id), "error", &user_error(e)?),
        },
        Err(e) => back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?),
    })
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let away = f.archived == "1";
    Ok(match pull(cx).archive_brewer(&f.id, away, None).await {
        Ok(()) => back(HERE, "saved", if away { "Archived; its brews keep it" } else { "Brought back" }),
        Err(e) => back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?),
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<BrewerForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).delete_brewer(&f.id, None).await {
        Ok(t) => crate::ui::undoable(HERE, &t),
        Err(e) => back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?),
    })
}
