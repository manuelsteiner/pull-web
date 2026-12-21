//! How often a machine is backflushed, on its own page in the settings slot.

use topcoat::{
    Result,
    context::Cx,
    router::{page, query_params},
    view::{View, view},
};

use super::{here, machine_id};
use crate::{
    app::Msg,
    ui::{guard, icon, notices, pull},
};

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let id = machine_id(cx)?.clone();
    let Ok(m) = pull(cx).machine(&id).await else {
        return Err(topcoat::router::error::not_found().into());
    };
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(here(&id))>icon(name: "back") (&m.name)</a>
            <div class="page-head"><h1>"Care intervals"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <form class="form" method="post" action=(format!("{}/care-settings", here(&id)))>
                <section class="card form">
                    <div class="field">
                        <label for="care-unit">"Count in"</label>
                        <select id="care-unit" name="unit">
                            <option value="shots" selected=(m.care_unit == "shots")>"Shots"</option>
                            <option value="days" selected=(m.care_unit == "days")>"Days"</option>
                        </select>
                    </div>
                    <div class="field-row two">
                        <div class="field">
                            <label for="care-bf">"Backflush every"</label>
                            <input id="care-bf" class="num-short" name="backflush_every" inputmode="numeric" value=(m.backflush_every.map(|v| v.to_string()).unwrap_or_default())>
                        </div>
                        <div class="field">
                            <label for="care-dt">"Detergent every"</label>
                            <input id="care-dt" class="num-short" name="detergent_every" inputmode="numeric" value=(m.detergent_every.map(|v| v.to_string()).unwrap_or_default())>
                        </div>
                    </div>
                    <span class="help">"Home defaults: 20 and 60 shots, or 7 and 21 days. Switching the unit with the numbers unchanged takes that unit's defaults. Empty: not tracked."</span>
                </section>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "check") "Save"</button>
                    <a class="pill" href=(here(&id))>icon(name: "close") "Cancel"</a>
                </div>
            </form>
        </main>
    })
}
