//! Grinders: a brew's grind is plain text, read as "this setting on this
//! grinder". New shots take the last shot's grinder, else the default.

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

const HERE: &str = "/settings/grinders";

fn plural(n: i64) -> String {
    format!("{n} {}", if n == 1 { "brew" } else { "brews" })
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
                                <details class="tool" data-sheet=(&g.name)>
                                    <summary>
                                        <span class="what">
                                            <span>(&g.name) if g.default_for_new { <span class="muted">" · default"</span> }</span>
                                            <span class="secondary">
                                                if g.archived_at.is_some() { "Archived · " }
                                                (plural(g.shots))
                                                if !g.note.is_empty() { " · " (&g.note) }
                                            </span>
                                        </span>
                                        icon(name: "edit")
                                    </summary>
                                    <form class="form" method="post" action="/settings/grinders/save">
                                        <input type="hidden" name="id" value=(&g.id)>
                                        <div class="field">
                                            <label for=(format!("n-{}", g.id))>"Name"</label>
                                            <input id=(format!("n-{}", g.id)) name="name" required="" maxlength="60" value=(&g.name)>
                                        </div>
                                        <div class="field">
                                            <label for=(format!("o-{}", g.id))>"Note"</label>
                                            <input id=(format!("o-{}", g.id)) name="note" maxlength="500" value=(&g.note)>
                                        </div>
                                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                                    </form>
                                    <div class="actions">
                                        if g.archived_at.is_none() && !g.default_for_new {
                                            <form method="post" action="/settings/grinders/default">
                                                <input type="hidden" name="id" value=(&g.id)>
                                                <button class="pill small" type="submit">icon(name: "check") "Make default"</button>
                                            </form>
                                        }
                                        <form method="post" action="/settings/grinders/archive">
                                            <input type="hidden" name="id" value=(&g.id)>
                                            if g.archived_at.is_some() {
                                                <input type="hidden" name="archived" value="0">
                                                <button class="pill small" type="submit">icon(name: "unarchive") "Bring back"</button>
                                            } else {
                                                <input type="hidden" name="archived" value="1">
                                                <button class="pill small" type="submit">icon(name: "archive") "Archive"</button>
                                            }
                                        </form>
                                        if g.shots == 0 {
                                            <form method="post" action="/settings/grinders/delete">
                                                <input type="hidden" name="id" value=(&g.id)>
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
            <details class="add new-item" data-sheet="New grinder">
                <summary class="pill">icon(name: "plus") "New grinder"</summary>
                <form class="form" method="post" action="/settings/grinders/add">
                    <div class="field">
                        <label for="g-name">"Name"</label>
                        <input id="g-name" name="name" required="" maxlength="60" placeholder="Hand grinder">
                    </div>
                    <div class="field">
                        <label for="g-note">"Note"</label>
                        <input id="g-note" name="note" maxlength="500">
                    </div>
                    <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add grinder"</button></div>
                </form>
            </details>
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
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).add_grinder(&f.name, &f.note, None).await {
        Ok(g) => back(HERE, "saved", &format!("Added {}", g.name)),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).edit_grinder(&f.id, &f.name, &f.note, None).await {
        Ok(g) => back(HERE, "saved", &format!("Saved {}", g.name)),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./default")]
pub async fn make_default(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).set_default_grinder(&f.id, true, None).await {
        Ok(()) => back(HERE, "saved", "Default set"),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let away = f.archived == "1";
    Ok(match pull(cx).archive_grinder(&f.id, away, None).await {
        Ok(()) => back(HERE, "saved", if away { "Archived; its brews keep it" } else { "Brought back" }),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<GrinderForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).delete_grinder(&f.id, None).await {
        Ok(t) => crate::ui::undoable(HERE, &t),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}
