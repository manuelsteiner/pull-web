//! Edit a machine's name, model, serial and note on its own page in the
//! settings slot, as gear items are: Save and Cancel back to the machine.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use super::{here, machine_id};
use crate::{
    app::Msg,
    ui::{back, guard, icon, notices, picture, picture_field, pull, user_error},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let id = machine_id(cx)?.clone();
    let Ok(m) = pull(cx).machine(&id).await else {
        return Err(topcoat::router::error::not_found().into());
    };
    let auto = pull_store::Machine { picture: None, ..m.clone() }.picture_shown();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(here(&id))>icon(name: "back") (&m.name)</a>
            <div class="page-head pic-head">picture(key: m.picture_shown(), class: "head") <div><h1>"Edit machine"</h1></div></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <form class="form" method="post" action=(format!("{}/edit", here(&id)))>
                <section class="card form">
                    <div class="field-row two">
                        <div class="field">
                            <label for="name">"Name"</label>
                            <input id="name" name="name" required="" maxlength="60" value=(&m.name)>
                        </div>
                        <div class="field">
                            <label for="model">"Model"</label>
                            <input id="model" name="model" maxlength="60" value=(&m.model)>
                        </div>
                    </div>
                    <div class="field">
                        <label for="serial">"Serial number"</label>
                        <input id="serial" name="serial" maxlength="60" autocomplete="off" spellcheck="false" value=(&m.serial)>
                    </div>
                    <div class="field">
                        <label for="note">"Note"</label>
                        <input id="note" name="note" maxlength="200" value=(&m.note)>
                    </div>
                    picture_field(kind: pull_domain::pictures::Kind::Machine, chosen: m.picture.clone(), auto: auto, from: "model name")
                </section>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                    <a class="pill" href=(here(&id))>icon(name: "close") "Cancel"</a>
                </div>
            </form>
        </main>
    })
}

#[derive(Deserialize)]
pub struct EditForm {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    serial: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    picture: String,
}

#[route(POST)]
pub async fn save(cx: &Cx, Form(f): Form<EditForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = machine_id(cx)?.clone();
    let input = pull_service::MachineInput { name: Some(f.name), model: Some(f.model), serial: Some(f.serial), note: Some(f.note), picture: Some(f.picture), ..Default::default() };
    match pull(cx).update_machine(&id, &input).await {
        Ok(_) => Ok(back(&here(&id), "saved", "Saved")),
        Err(e) => Ok(back(&format!("{}/edit", here(&id)), "error", &user_error(e)?)),
    }
}
