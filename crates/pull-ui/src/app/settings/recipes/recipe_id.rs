//! One recipe, or a new one (`new`), in the settings slot: its fields, then
//! Save, Archive and Delete in one row.

use topcoat::{
    Result,
    context::Cx,
    router::{module_param, page, query_params},
    view::{View, view},
};

use super::{HERE, recipe_fields};
use crate::{
    app::Msg,
    ui::{guard, icon, notices, pull},
};

module_param!(pub recipe_id: String else bad_request);

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let id = recipe_id(cx)?.clone();
    let r = if id == "new" {
        None
    } else {
        match p.recipe(&id).await {
            Ok(r) => Some(r),
            Err(_) => return Err(topcoat::router::error::not_found().into()),
        }
    };
    let title = r.as_ref().map(|r| r.name.clone()).unwrap_or_else(|| "New recipe".into());
    let status = r.as_ref().map(|r| format!("{}{} {}", if r.archived_at.is_some() { "Archived · " } else { "" }, r.brews, if r.brews == 1 { "brew" } else { "brews" }));
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(HERE)>icon(name: "back") "Recipes"</a>
            <div class="page-head"><h1>(&title)</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some(st) = &status { <p class="secondary lead">(st)</p> }
            <form class="form" method="post" action=(if r.is_some() { format!("{HERE}/save") } else { format!("{HERE}/add") })>
                if let Some(r) = &r { <input type="hidden" name="id" value=(&r.id)> }
                <section class="card form">
                    recipe_fields(key: "r".to_owned(), r: r.clone())
                </section>
                <div class="actions">
                    if let Some(r) = &r {
                        <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                        if r.archived_at.is_some() {
                            <button class="pill" type="submit" formaction=(format!("{HERE}/archive")) formnovalidate="" name="archived" value="0">icon(name: "unarchive") "Bring back"</button>
                        } else {
                            <button class="pill" type="submit" formaction=(format!("{HERE}/archive")) formnovalidate="" name="archived" value="1">icon(name: "archive") "Archive"</button>
                        }
                        <button class="pill danger push-end" type="submit" formaction=(format!("{HERE}/delete")) formnovalidate="">icon(name: "trash") "Delete"</button>
                    } else {
                        <button class="pill main" type="submit">icon(name: "plus") "Add recipe"</button>
                        <a class="pill" href=(HERE)>icon(name: "close") "Cancel"</a>
                    }
                </div>
            </form>
        </main>
    })
}
