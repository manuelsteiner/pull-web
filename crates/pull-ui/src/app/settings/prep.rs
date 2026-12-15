//! Prep tools: the owner's own list, for espresso (a distributor with its
//! setting, WDT, a tamper, a puck screen…), for filter (papers, a rinse…)
//! or both. Shots and brews carry them as ordered steps; a new shot copies
//! the steps of the last one, a new brew those of the last with its brewer.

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
    // Espresso first, then filter; a tool for both is in each list.
    let groups: Vec<(&'static str, Vec<pull_store::PrepTool>)> = [
        ("Espresso", tools.iter().filter(|t| t.for_espresso()).cloned().collect::<Vec<_>>()),
        ("Filter", tools.iter().filter(|t| t.for_filter()).cloned().collect()),
    ]
    .into_iter()
    .filter(|(_, l)| !l.is_empty())
    .collect();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Prep tools"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"Your prep tools and how you set them, for espresso, filter or both. A shot lists the steps in order; each new shot copies the steps of your last shot, whatever the bag, and each brew those of your last brew with the same brewer, so a settled routine needs no typing."</p>

            for (group, list) in &groups {
                <h2 class="group">(*group)</h2>
                <section class="card">
                    <ul class="list prep-tools">
                        for t in list {
                            <li>
                                <details class="tool" data-sheet=(&t.name)>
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
                                        <div class="field-row two">
                                            <div class="field">
                                                <label for=(format!("o-{}", t.id))>"Note"</label>
                                                <input id=(format!("o-{}", t.id)) name="note" maxlength="200" value=(&t.note)>
                                            </div>
                                            <div class="field">
                                                <label for=(format!("m-{}", t.id))>"For"</label>
                                                mode_select(id: format!("m-{}", t.id), selected: t.mode.clone())
                                            </div>
                                        </div>
                                        <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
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
                                            <form method="post" action="/settings/prep/delete">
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

            <details class="add new-item" data-sheet="New tool">
                <summary class="pill">icon(name: "plus") "New tool"</summary>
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
                    <div class="field-row two">
                        <div class="field">
                            <label for="t-note">"Note"</label>
                            <input id="t-note" name="note" maxlength="200">
                        </div>
                        <div class="field">
                            <label for="t-mode">"For"</label>
                            mode_select(id: "t-mode".to_owned(), selected: "espresso".to_owned())
                        </div>
                    </div>
                    <span class="help">"Leave the setting empty for steps like WDT, a puck screen or a rinse."</span>
                    <div class="actions"><button class="pill main" type="submit">icon(name: "plus") "Add tool"</button></div>
                </form>
            </details>
        </main>
    })
}

/// Where a tool is offered.
#[topcoat::view::component]
async fn mode_select(cx: &Cx, id: String, selected: String) -> Result<impl View> {
    let modes: [(&str, &str); 3] = [("espresso", "Espresso"), ("filter", "Filter"), ("both", "Both")];
    Ok(view! {
        <select class="pick" id=(&id) name="mode">
            for (v, l) in modes {
                <option value=(v) selected=(selected == v)>(l)</option>
            }
        </select>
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
    #[serde(default)]
    mode: String,
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<ToolForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    match p.add_prep_tool(&f.name, &f.setting, &f.note).await {
        Ok(t) => {
            if !f.mode.is_empty() && f.mode != t.mode
                && let Err(e) = p.set_prep_tool_mode(&t.id, &f.mode).await
            {
                return Ok(back(HERE, "error", &user_error(e)?));
            }
            Ok(back(HERE, "saved", &format!("Added {}", t.name)))
        }
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<ToolForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    match p.edit_prep_tool(&f.id, &f.name, &f.setting, &f.note).await {
        Ok(t) => {
            if !f.mode.is_empty() && f.mode != t.mode
                && let Err(e) = p.set_prep_tool_mode(&t.id, &f.mode).await
            {
                return Ok(back(HERE, "error", &user_error(e)?));
            }
            Ok(back(HERE, "saved", &format!("Saved {}", t.name)))
        }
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
        Ok(()) => Ok(back(HERE, "saved", if away { "Put away; shots and brews keep it" } else { "Brought back" })),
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
        Ok(t) => Ok(crate::ui::undoable(HERE, &t)),
        Err(e) => Ok(back(HERE, "error", &user_error(e)?)),
    }
}
