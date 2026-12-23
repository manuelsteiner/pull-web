//! Kettles: what heats a filter brew's water. A plain kettle is a name; a
//! smart one (today the Fellow Stagg EKG Pro) also has an address, and its
//! page shows it live and sets it, as the Micra's does.

pub mod kettle_id;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, route},
    view::{View, view},
};

use crate::ui::{back, guard, picture_field, pull, user_error};

pub(crate) const HERE: &str = "/settings/kettles";

pub(crate) fn here(id: &str) -> String {
    format!("{HERE}/{id}")
}

pub(crate) fn plural(n: i64) -> String {
    format!("{n} {}", if n == 1 { "brew" } else { "brews" })
}

/// A kettle's fields, on New kettle and in its Edit.
#[topcoat::view::component]
pub(crate) async fn kettle_fields(cx: &Cx, k: Option<pull_store::Kettle>) -> Result<impl View> {
    let chosen = k.as_ref().and_then(|k| k.picture.clone());
    let auto = k.as_ref().map_or("kettle-stove", |k| pull_store::Kettle { picture: None, ..k.clone() }.picture_shown());
    let (name, kind, address, note) = k.map(|k| (k.name, k.kind.unwrap_or_default(), k.address, k.note)).unwrap_or_default();
    Ok(view! {
        <div class="field-row two">
            <div class="field">
                <label for="k-name">"Name"</label>
                <input id="k-name" name="name" required="" maxlength="60" value=(&name) placeholder="Stagg EKG Pro">
            </div>
            <div class="field">
                <label for="k-kind">"Type"</label>
                <select class="pick" id="k-kind" name="kind">
                    <option value="" selected=(kind.is_empty()) data-secondary="A name for your brews">"Plain kettle"</option>
                    for (id, label) in pull_store::KETTLE_KINDS {
                        <option value=(id) selected=(kind == id) data-secondary="Shown live, set from PULL">(label)</option>
                    }
                </select>
            </div>
        </div>
        <div class="field">
            <label for="k-address">"Address"</label>
            <input id="k-address" name="address" maxlength="200" value=(&address) placeholder="fellow-ekg-pro.lan" autocomplete="off" autocapitalize="off" spellcheck="false">
            <span class="help">"For a smart kettle: its host name or IP on your network. This server talks to it; the app and the watch go through the server."</span>
        </div>
        <div class="field">
            <label for="k-note">"Note"</label>
            <input id="k-note" name="note" maxlength="200" value=(&note) placeholder="On the counter by the window">
        </div>
        picture_field(kind: pull_domain::pictures::Kind::Kettle, chosen: chosen, auto: auto, from: "k-kind k-name k-note")
    })
}

#[derive(Deserialize)]
pub struct KettleForm {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    address: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    archived: String,
    #[serde(default)]
    default: String,
    #[serde(default)]
    picture: String,
}

impl KettleForm {
    fn input(&self) -> pull_store::KettleInput {
        pull_store::KettleInput { name: self.name.clone(), kind: Some(self.kind.clone()).filter(|k| !k.is_empty()), address: self.address.clone(), note: self.note.clone() }
    }
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<KettleForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).add_kettle(&f.input(), None).await {
        Ok(k) => match pull(cx).set_picture(pull_domain::pictures::Kind::Kettle, &k.id, &f.picture, None).await {
            Ok(()) => back(&here(&k.id), "saved", &format!("Added {}", k.name)),
            Err(e) => back(&format!("{}/edit", here(&k.id)), "error", &user_error(e)?),
        },
        Err(e) => back(&here("new"), "error", &user_error(e)?),
    })
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<KettleForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).edit_kettle(&f.id, &f.input(), None).await {
        Ok(k) => match pull(cx).set_picture(pull_domain::pictures::Kind::Kettle, &k.id, &f.picture, None).await {
            Ok(()) => back(&here(&k.id), "saved", &format!("Saved {}", k.name)),
            Err(e) => back(&format!("{}/edit", here(&k.id)), "error", &user_error(e)?),
        },
        Err(e) => back(&format!("{}/edit", here(&f.id)), "error", &user_error(e)?),
    })
}

#[route(POST "./default")]
pub async fn make_default(cx: &Cx, Form(f): Form<KettleForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let on = f.default == "1";
    Ok(match pull(cx).set_default_kettle(&f.id, on, None).await {
        Ok(()) => back(&here(&f.id), "saved", if on { "Made default" } else { "Removed as default" }),
        Err(e) => back(&here(&f.id), "error", &user_error(e)?),
    })
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<KettleForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let away = f.archived == "1";
    Ok(match pull(cx).archive_kettle(&f.id, away, None).await {
        Ok(()) => back(&here(&f.id), "saved", if away { "Archived; its brews keep it" } else { "Brought back" }),
        Err(e) => back(&here(&f.id), "error", &user_error(e)?),
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx, Form(f): Form<KettleForm>) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).delete_kettle(&f.id, None).await {
        Ok(t) => crate::ui::undoable("/settings", &t),
        Err(e) => back(&here(&f.id), "error", &user_error(e)?),
    })
}
