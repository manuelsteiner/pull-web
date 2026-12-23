//! Grinders: a brew's grind is plain text, read as "this setting on this
//! grinder". New shots take the last shot's grinder, else the default.

pub mod grinder_id;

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

pub(crate) const HERE: &str = "/settings/grinders";

pub(crate) fn plural(n: i64) -> String {
    format!("{n} {}", if n == 1 { "brew" } else { "brews" })
}

/// A grinder's fields, on its page and on New grinder.
#[topcoat::view::component]
pub(crate) async fn grinder_fields(cx: &Cx, g: Option<pull_store::Grinder>) -> Result<impl View> {
    let chosen = g.as_ref().and_then(|g| g.picture.clone());
    let auto = g.as_ref().map_or("grinder", |g| pull_store::Grinder { picture: None, ..g.clone() }.picture_shown());
    let (name, note) = g.map(|g| (g.name, g.note)).unwrap_or_default();
    Ok(view! {
        <div class="field">
            <label for="g-name">"Name"</label>
            <input id="g-name" name="name" required="" maxlength="60" value=(&name) placeholder="Hand grinder">
        </div>
        <div class="field">
            <label for="g-note">"Note"</label>
            <input id="g-note" name="note" maxlength="500" value=(&note)>
        </div>
        picture_field(kind: pull_domain::pictures::Kind::Grinder, chosen: chosen, auto: auto, from: "g-name g-note")
    })
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let grinders = p.grinders().await?;
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Grinders"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"A brew's grind is the setting on its grinder. A new shot takes the grinder of your last shot, else the default; a filter brew takes your last filter brew's. The grind is filled in only from earlier brews on the same grinder."</p>
            if !grinders.is_empty() {
                <section class="card">
                    <ul class="list prep-tools">
                        for g in &grinders {
                            <li>
                                <a class="tool" href=(format!("{HERE}/{}", g.id))>
                                    picture(key: g.picture_shown(), class: "row")
                                    <span class="what">
                                        <span>(&g.name) if g.default_for_new { crate::ui::default_mark() }</span>
                                        <span class="secondary">
                                            if g.archived_at.is_some() { "Archived · " }
                                            (plural(g.shots))
                                            if !g.note.is_empty() { " · " (&g.note) }
                                        </span>
                                    </span>
                                    icon(name: "edit")
                                </a>
                            </li>
                        }
                    </ul>
                </section>
            }
            <div class="actions"><a class="pill" href=(format!("{HERE}/new"))>icon(name: "plus") "New grinder"</a></div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct GrinderForm {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    archived: String,
    #[serde(default)]
    picture: String,
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).add_grinder(&f.name, &f.note, None).await {
        Ok(g) => match pull(cx).set_picture(pull_domain::pictures::Kind::Grinder, &g.id, &f.picture, None).await {
            Ok(()) => back(HERE, "saved", &format!("Added {}", g.name)),
            Err(e) => back(&format!("{HERE}/{}", g.id), "error", &user_error(e)?),
        },
        Err(e) => back(&format!("{HERE}/new"), "error", &user_error(e)?),
    })
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).edit_grinder(&f.id, &f.name, &f.note, None).await {
        Ok(g) => match pull(cx).set_picture(pull_domain::pictures::Kind::Grinder, &g.id, &f.picture, None).await {
            Ok(()) => back(HERE, "saved", &format!("Saved {}", g.name)),
            Err(e) => back(&format!("{HERE}/{}", g.id), "error", &user_error(e)?),
        },
        Err(e) => back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?),
    })
}

#[route(POST "./default")]
pub async fn make_default(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).set_default_grinder(&f.id, true, None).await {
        Ok(()) => back(HERE, "saved", "Made default"),
        Err(e) => back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?),
    })
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let away = f.archived == "1";
    Ok(match pull(cx).archive_grinder(&f.id, away, None).await {
        Ok(()) => back(HERE, "saved", if away { "Archived; its brews keep it" } else { "Brought back" }),
        Err(e) => back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?),
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).delete_grinder(&f.id, None).await {
        Ok(t) => crate::ui::undoable(HERE, &t),
        Err(e) => back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?),
    })
}
