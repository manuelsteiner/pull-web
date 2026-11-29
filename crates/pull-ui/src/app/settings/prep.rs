//! Puck prep tools: the owner's own list (a distributor with its setting,
//! WDT, a tamper, a puck screen…). Shots carry them as ordered steps; a new
//! shot copies the steps of the last one (see the shot's edit page).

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

const HERE: &str = "/settings/prep";

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let tools = p.prep_tools().await?;
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Puck prep"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"Your prep tools and how you set them. A shot lists the steps in order; each new shot copies the steps of the bag's last shot, or of your last shot, so a settled routine needs no typing. Change it on a shot and the next ones follow."</p>

            if !tools.is_empty() {
                <section class="card">
                    <ul class="list prep-tools">
                        for t in &tools {
                            <li>
                                <details class="tool">
                                    <summary>
                                        <span class="what">
                                            <span>(&t.name) if !t.setting.is_empty() { <span class="muted">" · " (&t.setting)</span> }</span>
                                            <span class="secondary">
                                                if t.archived_at.is_some() { "Put away · " }
                                                (plural(t.shots as usize, "shot", "shots"))
                                                if !t.note.is_empty() { " · " (&t.note) }
                                            </span>
                                        </span>
                                        icon(name: "edit")
                                    </summary>
                                    <form class="form" method="post" action="/settings/prep/save">
                                        <input type="hidden" name="id" value=(&t.id)>
                                        <div class="field-row two">
                                            <div class="field">
                                                <label for=(format!("n-{}", t.id))>"Name"</label>
                                                <input id=(format!("n-{}", t.id)) name="name" required="" maxlength="40" value=(&t.name)>
                                            </div>
                                            <div class="field">
                                                <label for=(format!("s-{}", t.id))>"Usual setting"</label>
                                                <input id=(format!("s-{}", t.id)) name="setting" maxlength="40" value=(&t.setting) autocomplete="off">
                                            </div>
                                        </div>
                                        <div class="field">
                                            <label for=(format!("o-{}", t.id))>"Note"</label>
                                            <input id=(format!("o-{}", t.id)) name="note" maxlength="200" value=(&t.note)>
                                        </div>
                                        <div class="actions"><button class="pill main" type="submit">"Save"</button></div>
                                    </form>
                                    <div class="actions">
                                        <form method="post" action="/settings/prep/archive">
                                            <input type="hidden" name="id" value=(&t.id)>
                                            if t.archived_at.is_some() {
                                                <input type="hidden" name="archived" value="0">
                                                <button class="pill small" type="submit">icon(name: "unarchive") "Bring back"</button>
                                            } else {
                                                <input type="hidden" name="archived" value="1">
                                                <button class="pill small" type="submit">icon(name: "archive") "Put away"</button>
                                            }
                                        </form>
                                        if t.shots == 0 {
                                            <form method="post" action="/settings/prep/delete" data-confirm=(format!("Delete {}?", t.name))>
                                                <input type="hidden" name="id" value=(&t.id)>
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

            <section class="card">
                <div class="section-head"><h2>icon(name: "plus") "New tool"</h2></div>
                <form class="form" method="post" action="/settings/prep/add">
                    <div class="field-row two">
                        <div class="field">
                            <label for="t-name">"Name"</label>
                            <input id="t-name" name="name" required="" maxlength="40" placeholder="Distributor">
                        </div>
                        <div class="field">
                            <label for="t-setting">"Usual setting"</label>
                            <input id="t-setting" name="setting" maxlength="40" placeholder="4" autocomplete="off">
                        </div>
                    </div>
                    <div class="field">
                        <label for="t-note">"Note"</label>
                        <input id="t-note" name="note" maxlength="200">
                        <span class="help">"Leave the setting empty for steps like WDT or a puck screen."</span>
                    </div>
                    <div class="actions"><button class="pill main" type="submit">"Add tool"</button></div>
                </form>
            </section>
        </main>
    })
}

#[derive(Deserialize)]
pub struct ToolForm {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    setting: String,
    #[serde(default)]
    note: String,
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<ToolForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).add_prep_tool(&f.name, &f.setting, &f.note).await {
        Ok(t) => Ok(back(HERE, "saved", &format!("Added {}", t.name))),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<ToolForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).edit_prep_tool(&f.id, &f.name, &f.setting, &f.note).await {
        Ok(t) => Ok(back(HERE, "saved", &format!("Saved {}", t.name))),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct ArchiveForm {
    id: String,
    #[serde(default)]
    archived: String,
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<ArchiveForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let away = f.archived == "1";
    match pull(cx).archive_prep_tool(&f.id, away).await {
        Ok(()) => Ok(back(HERE, "saved", if away { "Put away; shots keep it" } else { "Brought back" })),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct IdForm {
    id: String,
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<IdForm>) -> Result<SeeOther> {
    guard(cx).await?;
    match pull(cx).delete_prep_tool(&f.id).await {
        Ok(()) => Ok(back(HERE, "saved", "Deleted")),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}
