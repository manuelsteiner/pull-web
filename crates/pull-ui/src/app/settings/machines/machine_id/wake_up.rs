//! A new wake-up time for a machine, on its own page in the settings slot.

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
    let cv = pull_service::machine_cloud_view(&m).unwrap_or_default();
    // Only for a machine whose schedule the cloud can change.
    if !cv.pointer("/wake_ups").is_some_and(|v| v.is_object()) {
        return Err(topcoat::router::error::not_found().into());
    }
    let steam = cv.pointer("/wake_ups/steam_supported").is_some_and(|v| v == true);
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(here(&id))>icon(name: "back") (&m.name)</a>
            <div class="page-head"><h1>"New wake-up time"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <form class="form" method="post" action=(format!("{}/wake-add", here(&id)))>
                <section class="card form">
                    <div class="field-row two">
                        <div class="field"><label for="w-on">"On at"</label><input id="w-on" name="on" type="time" required="" value="07:00"></div>
                        <div class="field"><label for="w-off">"Off at"</label><input id="w-off" name="off" type="time" required="" value="09:00"></div>
                    </div>
                    <fieldset class="days">
                        <legend class="label">"Days"</legend>
                        for (d, short) in [("Monday", "Mon"), ("Tuesday", "Tue"), ("Wednesday", "Wed"), ("Thursday", "Thu"), ("Friday", "Fri"), ("Saturday", "Sat"), ("Sunday", "Sun")] {
                            <label><input type="checkbox" name=(d) value="1" checked=(!matches!(d, "Saturday" | "Sunday"))><span>(short)</span></label>
                        }
                    </fieldset>
                    if steam {
                        <label class="check"><input type="checkbox" name="steam" value="true"><span>"Steam boiler on too"</span></label>
                    }
                </section>
                <div class="actions">
                    <button class="pill main" type="submit">icon(name: "plus") "Add wake-up time"</button>
                    <a class="pill" href=(here(&id))>icon(name: "close") "Cancel"</a>
                </div>
            </form>
        </main>
    })
}
