use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, query_params, route,
    },
    view::{View, view},
};

use super::BeanForm;
use crate::{
    app::{Msg, beans::bean_id},
    ui::{back, guard, notices, pull, user_error},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let roasters = pull(cx).roasters().await?;
    let msg = query_params::<Msg>(cx)?.clone();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/">"‹ Beans"</a>
            <div class="page-head"><h1>"New bag"</h1></div>
            notices(saved: None, error: msg.error.clone())
            <form class="card form" method="post" action=(href!(create))>
                <div class="field">
                    <label for="name">"Name"</label>
                    <input id="name" name="name" required="" maxlength="80" placeholder="Hartume" autofocus="">
                    <span class="help">"What's on the bag, without the roaster."</span>
                </div>
                <div class="field">
                    <label for="origin">"Origin line"</label>
                    <input id="origin" name="origin" maxlength="120" placeholder="Ethiopia, natural" data-hubline="">
                    <span class="help">"The hub's second line. Short: about 26 characters fit."</span>
                </div>
                <div class="field">
                    <label for="roaster">"Roaster"</label>
                    <input id="roaster" name="roaster" list="roasters" maxlength="80" placeholder="Example Roasters">
                    <datalist id="roasters">
                        for r in &roasters {
                            <option value=(&r.name)></option>
                        }
                    </datalist>
                </div>
                <div class="field-row">
                    <div class="field">
                        <label for="target_g">"Target"</label>
                        <div class="with-unit"><input id="target_g" name="target_g" inputmode="numeric" placeholder="36"><span class="u">"g out"</span></div>
                    </div>
                    <div class="field">
                        <label for="dose_g">"Dose"</label>
                        <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" placeholder="18.0"><span class="u">"g in"</span></div>
                    </div>
                </div>
                <div class="field-row">
                    <div class="field">
                        <label for="roast_date">"Roasted"</label>
                        <input id="roast_date" name="roast_date" type="date">
                    </div>
                    <div class="field">
                        <label for="bag_g">"Bag size"</label>
                        <div class="with-unit"><input id="bag_g" name="bag_g" inputmode="numeric" placeholder="250"><span class="u">"g"</span></div>
                    </div>
                </div>
                <div class="field">
                    <label for="url">"Shop page"</label>
                    <input id="url" name="url" type="url" placeholder="https://example.com/hartume">
                </div>
                <div class="field">
                    <label for="note">"Note"</label>
                    <textarea id="note" name="note" maxlength="2000"></textarea>
                </div>
                <span class="help dim">"Empty target and dose take the last bag of the same coffee, else 36 g and 18 g."</span>
                <div class="actions"><button class="pill main" type="submit">"Add bag"</button><a class="pill" href="/">"Cancel"</a></div>
            </form>
        </main>
    })
}

#[route(POST)]
pub async fn create(cx: &Cx, Form(f): Form<BeanForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let here = href!(page).resolve(cx);
    let mut input = match f.input() {
        Ok(i) => i,
        Err(e) => return Ok(back(&here, "error", &e)),
    };
    // Unset dose means "take the default" on create.
    if input.dose_dg == Some(None) {
        input.dose_dg = None;
    }
    match pull(cx).create_bean(&input, None).await {
        Ok(b) => Ok(see_other(format!("{}?saved=Added", href!(bean_id::page, crate::app::beans::bean_id: b.row.id).resolve(cx)))),
        Err(e) => Ok(back(&here, "error", &user_error(e)?)),
    }
}
