//! One grinder, or a new one (`new`), in the settings slot: its fields, then
//! Save, Make default, Archive and Delete in one row.

use topcoat::{
    Result,
    context::Cx,
    router::{module_param, page, query_params},
    view::{View, view},
};

use super::{HERE, grinder_fields, plural};
use crate::{
    app::Msg,
    ui::{guard, icon, notices, picture_pick, pull},
};

module_param!(pub grinder_id: String else bad_request);

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let id = grinder_id(cx)?.clone();
    let g = if id == "new" {
        None
    } else {
        match p.grinder(&id).await {
            Ok(x) => Some(x),
            Err(_) => return Err(topcoat::router::error::not_found().into()),
        }
    };
    let chosen = g.as_ref().and_then(|x| x.picture.clone());
    let auto = g.as_ref().map_or("grinder", |x| pull_store::Grinder { picture: None, ..x.clone() }.picture_shown());
    let title = g.as_ref().map(|x| x.name.clone()).unwrap_or_else(|| "New grinder".into());
    let status = g.as_ref().map(|x| format!("{}{}", if x.archived_at.is_some() { "Archived · " } else { "" }, plural(x.shots)));
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(HERE)>icon(name: "back") "Grinders"</a>
            <div class="page-head pic-head">
                picture_pick(kind: pull_domain::pictures::Kind::Grinder, chosen: chosen, auto: auto, from: "g-name g-note")
                <div>
                    <h1>(&title) if g.as_ref().is_some_and(|x| x.default_for_new) { crate::ui::default_mark() }</h1>
                    if let Some(st) = &status { <p class="secondary">(st)</p> }
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <form class="form" id="gear" method="post" action=(if g.is_some() { format!("{HERE}/save") } else { format!("{HERE}/add") })>
                if let Some(x) = &g { <input type="hidden" name="id" value=(&x.id)> }
                <section class="card form">
                    grinder_fields(g: g.clone())
                </section>
                <div class="actions">
                    if let Some(x) = &g {
                        <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                        if x.archived_at.is_some() {
                            <button class="pill" type="submit" formaction=(format!("{HERE}/archive")) formnovalidate="" name="archived" value="0">icon(name: "unarchive") "Bring back"</button>
                        } else {
                            <button class="pill" type="submit" formaction=(format!("{HERE}/archive")) formnovalidate="" name="archived" value="1">icon(name: "archive") "Archive"</button>
                        }
                        if x.archived_at.is_none() && !x.default_for_new {
                            <button class="pill" type="submit" formaction=(format!("{HERE}/default")) formnovalidate="">icon(name: "check") "Make default"</button>
                        }
                        if x.shots == 0 {
                            <button class="pill danger push-end" type="submit" formaction=(format!("{HERE}/delete")) formnovalidate="">icon(name: "trash") "Delete"</button>
                        }
                    } else {
                        <button class="pill main" type="submit">icon(name: "plus") "Add grinder"</button>
                        <a class="pill" href=(HERE)>icon(name: "close") "Cancel"</a>
                    }
                </div>
            </form>
        </main>
    })
}
