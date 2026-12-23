//! Prep tools: the owner's own list, for espresso (a distributor with its
//! setting, WDT, a tamper, a puck screen…), for filter (papers, a rinse…)
//! or both. Shots and brews carry them as ordered steps; a new shot copies
//! the steps of the last one, a new brew those of the last with its brewer.

pub mod tool_id;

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

pub(crate) const HERE: &str = "/settings/prep";

pub(crate) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A tool's fields, on its page and on New tool.
#[topcoat::view::component]
pub(crate) async fn tool_fields(cx: &Cx, t: Option<pull_store::PrepTool>) -> Result<impl View> {
    let new = t.is_none();
    let chosen = t.as_ref().and_then(|t| t.picture.clone());
    let auto = t.as_ref().map_or("tools", |t| pull_store::PrepTool { picture: None, ..t.clone() }.picture_shown());
    let (name, setting, note, mode) = t.map(|t| (t.name, t.setting, t.note, t.mode)).unwrap_or_else(|| (String::new(), String::new(), String::new(), "espresso".into()));
    Ok(view! {
        <div class="field-row two">
            <div class="field">
                <label for="t-name">"Name"</label>
                <input id="t-name" name="name" required="" maxlength="40" value=(&name) placeholder="Distributor">
            </div>
            <div class="field">
                <label for="t-setting">"Usual setting"</label>
                <input id="t-setting" name="setting" maxlength="40" value=(&setting) placeholder="4" autocomplete="off">
            </div>
        </div>
        <div class="field-row two">
            <div class="field">
                <label for="t-note">"Note"</label>
                <input id="t-note" name="note" maxlength="200" value=(&note)>
            </div>
            <div class="field">
                <label for="t-mode">"For"</label>
                mode_select(id: "t-mode".to_owned(), selected: mode.clone())
            </div>
        </div>
        picture_field(kind: pull_domain::pictures::Kind::Prep, chosen: chosen, auto: auto, from: "t-name t-note")
        if new { <span class="help">"Leave the setting empty for steps like WDT, a puck screen or a rinse."</span> }
    })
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
                                <a class="tool" href=(format!("{HERE}/{}", t.id))>
                                    picture(key: t.picture_shown(), class: "row")
                                    <span class="what">
                                        <span>(&t.name) if !t.setting.is_empty() { <span class="muted">" · " (&t.setting)</span> }</span>
                                        <span class="secondary">
                                            if t.archived_at.is_some() { "Archived · " }
                                            (plural(t.shots as usize, "brew", "brews"))
                                            if !t.note.is_empty() { " · " (&t.note) }
                                        </span>
                                    </span>
                                    icon(name: "edit")
                                </a>
                            </li>
                        }
                    </ul>
                </section>
            }
            <div class="actions"><a class="pill" href=(format!("{HERE}/new"))>icon(name: "plus") "New tool"</a></div>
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
    #[serde(default)]
    picture: String,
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
                return Ok(back(&format!("{HERE}/{}", t.id), "error", &user_error(e)?));
            }
            if let Err(e) = p.set_picture(pull_domain::pictures::Kind::Prep, &t.id, &f.picture, None).await {
                return Ok(back(&format!("{HERE}/{}", t.id), "error", &user_error(e)?));
            }
            Ok(back(HERE, "saved", &format!("Added {}", t.name)))
        }
        Err(e) => Ok(back(&format!("{HERE}/new"), "error", &user_error(e)?)),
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
                return Ok(back(&format!("{HERE}/{}", t.id), "error", &user_error(e)?));
            }
            if let Err(e) = p.set_picture(pull_domain::pictures::Kind::Prep, &t.id, &f.picture, None).await {
                return Ok(back(&format!("{HERE}/{}", t.id), "error", &user_error(e)?));
            }
            Ok(back(HERE, "saved", &format!("Saved {}", t.name)))
        }
        Err(e) => Ok(back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?)),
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
        Ok(()) => Ok(back(HERE, "saved", if away { "Archived; shots and brews keep it" } else { "Brought back" })),
        Err(e) => Ok(back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?)),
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
        Err(e) => Ok(back(&format!("{HERE}/{}", f.id), "error", &user_error(e)?)),
    }
}
