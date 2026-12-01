//! Resting windows: per roast degree, the days off roast a bag is at its
//! best for espresso (pull_domain::roast has the researched defaults and
//! their sources). A bag can have its own window on its form.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, guard, icon, notices, pull, user_error},
};

const HERE: &str = "/settings/roast";

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let w = p.rest_windows().await?;
    let rows: Vec<(&'static str, &'static str, i64, i64, i64, i64)> = pull_domain::roast::DEFAULT_WINDOWS
        .iter()
        .map(|(k, df, dt)| {
            let (f, t) = w.get(k).unwrap_or((*df, *dt));
            (*k, pull_domain::roast::level_label(k).unwrap_or(k), f, t, *df, *dt)
        })
        .collect();
    let is_default = w.is_default();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/settings">icon(name: "back") "Settings"</a>
            <div class="page-head"><h1>"Resting windows"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <p class="secondary lead">"How many days off roast a bag is best for espresso, by roast. A bag shows Resting, In its window or Past its best from these; a bag can have its own window on its form."</p>
            <section class="card">
                <form class="form" method="post" action="/settings/roast/save">
                    <div class="rest-table">
                        for (k, label, f, t, df, dt) in &rows {
                            <span class="lvl">(*label)</span>
                            <input class="num-short" name=(format!("{k}_from")) inputmode="numeric" required="" value=(*f) aria-label=(format!("{label}: from day")) placeholder=(*df)>
                            <span aria-hidden="true">"–"</span>
                            <input class="num-short" name=(format!("{k}_to")) inputmode="numeric" required="" value=(*t) aria-label=(format!("{label}: to day")) placeholder=(*dt)>
                            <span class="secondary">"days"</span>
                        }
                    </div>
                    <div class="actions"><button class="pill main" type="submit">icon(name: "check") "Save"</button></div>
                </form>
                // The suggestion only where it says something: when a value differs.
                if !is_default {
                    <form method="post" action="/settings/roast/reset" class="rest-reset">
                        <span class="help">"Suggested: light 10–21, medium 7–14, dark 3–10 days."</span>
                        <button class="pill small" type="submit">icon(name: "refresh") "Reset to suggested"</button>
                    </form>
                }
            </section>
        </main>
    })
}

#[derive(Deserialize)]
pub struct WindowsForm {
    #[serde(flatten)]
    f: std::collections::HashMap<String, String>,
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(form): Form<WindowsForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let mut w = p.rest_windows().await?;
    for (k, label) in pull_domain::roast::LEVELS {
        let num = |s: &str| form.f.get(&format!("{k}_{s}")).and_then(|v| v.trim().parse::<i64>().ok());
        let (Some(f), Some(t)) = (num("from"), num("to")) else {
            return Ok(back(HERE, "error", &format!("{label}: enter both days as whole numbers.")));
        };
        if let Err(e) = pull_domain::roast::check_window(f, t) {
            return Ok(back(HERE, "error", &format!("{label}: {}", e.0)));
        }
        w.set(k, (f, t));
    }
    Ok(match p.set_rest_windows(&w).await {
        Ok(()) => back(HERE, "saved", "Saved"),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}

#[route(POST "./reset")]
pub async fn reset(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    Ok(match pull(cx).reset_rest_windows().await {
        Ok(t) => crate::ui::undoable(HERE, &t),
        Err(e) => back(HERE, "error", &user_error(e)?),
    })
}
