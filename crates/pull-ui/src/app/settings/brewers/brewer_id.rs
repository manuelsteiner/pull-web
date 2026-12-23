//! One brewer, or a new one (`new`), in the settings slot: its fields, then
//! Save, Archive and Delete in one row.

use topcoat::{
    Result,
    context::Cx,
    router::{module_param, page, query_params},
    view::{View, view},
};

use super::{HERE, brewer_fields, plural};
use crate::{
    app::Msg,
    ui::{guard, icon, notices, picture_pick, pull},
};

module_param!(pub brewer_id: String else bad_request);

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let id = brewer_id(cx)?.clone();
    let w = if id == "new" {
        None
    } else {
        match p.brewer(&id).await {
            Ok(x) => Some(x),
            Err(_) => return Err(topcoat::router::error::not_found().into()),
        }
    };
    let chosen = w.as_ref().and_then(|x| x.picture.clone());
    let auto = w.as_ref().map_or("dripper", |x| pull_store::Brewer { picture: None, ..x.clone() }.picture_shown());
    let title = w.as_ref().map(|x| x.name.clone()).unwrap_or_else(|| "New brewer".into());
    let status = w.as_ref().map(|x| format!("{}{}", if x.archived_at.is_some() { "Archived · " } else { "" }, plural(x.brews)));
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(HERE)>icon(name: "back") "Brewers"</a>
            <div class="page-head pic-head">
                picture_pick(kind: pull_domain::pictures::Kind::Brewer, chosen: chosen, auto: auto, from: "w-name", method: Some("w-method"))
                <div>
                    <h1>(&title)</h1>
                    if let Some(st) = &status { <p class="secondary">(st)</p> }
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <form class="form" id="gear" method="post" action=(if w.is_some() { format!("{HERE}/save") } else { format!("{HERE}/add") })>
                if let Some(x) = &w { <input type="hidden" name="id" value=(&x.id)> }
                <section class="card form">
                    brewer_fields(w: w.clone())
                </section>
                <div class="actions">
                    if let Some(x) = &w {
                        <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                        if x.archived_at.is_some() {
                            <button class="pill" type="submit" formaction=(format!("{HERE}/archive")) formnovalidate="" name="archived" value="0">icon(name: "unarchive") "Bring back"</button>
                        } else {
                            <button class="pill" type="submit" formaction=(format!("{HERE}/archive")) formnovalidate="" name="archived" value="1">icon(name: "archive") "Archive"</button>
                        }
                        if x.brews == 0 {
                            <button class="pill danger push-end" type="submit" formaction=(format!("{HERE}/delete")) formnovalidate="">icon(name: "trash") "Delete"</button>
                        }
                    } else {
                        <button class="pill main" type="submit">icon(name: "plus") "Add brewer"</button>
                        <a class="pill" href=(HERE)>icon(name: "close") "Cancel"</a>
                    }
                </div>
            </form>
        </main>
    })
}
