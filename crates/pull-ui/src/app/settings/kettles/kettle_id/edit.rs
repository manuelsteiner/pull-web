//! Edit a kettle on its own page in the settings slot, as gear items are:
//! its fields, then Save and Cancel back to the kettle.

use topcoat::{
    Result,
    context::Cx,
    router::{page, query_params},
    view::{View, view},
};

use super::super::{HERE, here, kettle_fields};
use super::kettle_id;
use crate::{
    app::Msg,
    ui::{guard, icon, notices, pull},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let id = kettle_id(cx)?.clone();
    let Ok(k) = pull(cx).kettle(&id).await else {
        return Err(topcoat::router::error::not_found().into());
    };
    let auto = pull_store::Kettle { picture: None, ..k.clone() }.picture_shown();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(here(&id))>icon(name: "back") (&k.name)</a>
            <div class="page-head pic-head">crate::ui::picture_pick(kind: pull_domain::pictures::Kind::Kettle, chosen: k.picture.clone(), auto: auto, from: "k-kind k-name k-note") <div><h1>"Edit kettle"</h1></div></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <form class="form" id="gear" method="post" action=(format!("{HERE}/save"))>
                <input type="hidden" name="id" value=(&k.id)>
                <section class="card form">
                    kettle_fields(k: Some(k.clone()))
                </section>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                    <a class="pill" href=(here(&id))>icon(name: "close") "Cancel"</a>
                </div>
            </form>
        </main>
    })
}
