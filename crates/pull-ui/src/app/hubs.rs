//! Hubs: last seen, firmware, time zone, the shared pick; add a hub.

pub mod hub_id;

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, href, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, guard, notices, pull, user_error},
};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct Added {
    pub added: Option<String>,
}

/// New hub tokens wait here for one page view, so the token never sits in a
/// URL (browser history, proxy logs).
static NEW_TOKENS: std::sync::Mutex<Vec<(String, String, String, i64)>> = std::sync::Mutex::new(Vec::new());

fn take_token(key: &str) -> Option<(String, String)> {
    let mut v = NEW_TOKENS.lock().ok()?;
    let now = pull_service::now();
    v.retain(|t| now - t.3 < 300);
    let i = v.iter().position(|t| t.0 == key)?;
    let (_, name, token, _) = v.remove(i);
    Some((name, token))
}

fn seen(t: Option<i64>) -> (String, &'static str) {
    let Some(t) = t else { return ("never seen".into(), "") };
    let ago = pull_service::now() - t;
    let text = match ago {
        a if a < 90 => "seen just now".to_owned(),
        a if a < 3600 => format!("seen {} min ago", a / 60),
        a if a < 86400 => format!("seen {} h ago", a / 3600),
        a => format!("seen {} days ago", a / 86400),
    };
    (text, if ago < 3600 { "dot green" } else if ago > 86400 { "dot amber" } else { "" })
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let hubs = p.hubs().await?;
    let beans = p.beans(Some(false)).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let added = query_params::<Added>(cx)?.clone().added.and_then(|k| take_token(&k));
    Ok(view! {
        <main id="main" class="narrow">
            <div class="page-head"><h1>"Hubs"</h1></div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some((name, token)) = &added {
                <div class="card">
                    <h2>"Token for " (name)</h2>
                    <p class="secondary">"Shown once. Put it into the hub's setup page (Hub token), with this server as the Server."</p>
                    <div class="token" id="new-token">(token)</div>
                    <div class="actions" style="margin-top:12px"><button class="pill small" type="button" data-copy="new-token">"Copy"</button></div>
                </div>
            }
            for h in &hubs {
                <div class="card rows">
                    <h2>(&h.name)</h2>
                    <div class="r">
                        <span class="l">"Status"</span>
                        <span>
                            if !seen(h.last_seen_at).1.is_empty() { <span class=(seen(h.last_seen_at).1)></span> }
                            (seen(h.last_seen_at).0)
                            if let Some(v) = &h.version { " · " (v) }
                            if p.hub_online(&h.id) { " · " <span class="green">"listening"</span> }
                        </span>
                    </div>
                    <form class="r" method="post" action=(href!(hub_id::pick, hub_id: h.id.clone()))>
                        <label class="l" for=(format!("pick-{}", h.id))>"Next bean"</label>
                        <span class="actions">
                            <select id=(format!("pick-{}", h.id)) name="bean_id" style="height:40px;min-width:180px" onchange="this.form.submit()">
                                <option value="">"No pick (the hub decides)"</option>
                                for b in &beans {
                                    <option value=(&b.row.id) selected=(h.pick_bean_id.as_deref() == Some(b.row.id.as_str()))>(&b.row.name) " · " (b.row.target_g) " g"</option>
                                }
                            </select>
                            if h.pick_bean_id.is_some() {
                                if h.pick_seen_at.is_some() { <span class="green secondary">"on the hub"</span> } else { <span class="dim secondary">"not fetched yet"</span> }
                            }
                            <noscript><button class="pill small" type="submit">"Pick"</button></noscript>
                        </span>
                    </form>
                    <form class="r" method="post" action=(href!(hub_id::tz, hub_id: h.id.clone()))>
                        <label class="l" for=(format!("tz-{}", h.id))>"Time zone"</label>
                        <span class="actions">
                            <input id=(format!("tz-{}", h.id)) name="tz" value=(&h.tz) placeholder="CET-1CEST,M3.5.0,M10.5.0/3" style="height:40px;min-width:240px">
                            <button class="pill small" type="submit">"Save"</button>
                        </span>
                    </form>
                </div>
            }
            <form class="card form" method="post" action=(href!(add))>
                <h2>"Add a hub"</h2>
                <div class="field-row">
                    <div class="field">
                        <label for="hub-name">"Name"</label>
                        <input id="hub-name" name="name" required="" maxlength="60" placeholder="kitchen">
                    </div>
                    <div class="field">
                        <label for="hub-tz">"Time zone rule"</label>
                        <input id="hub-tz" name="tz" value="CET-1CEST,M3.5.0,M10.5.0/3">
                    </div>
                </div>
                <div class="actions"><button class="pill main" type="submit">"Add hub"</button></div>
            </form>
        </main>
    })
}

#[derive(Deserialize)]
pub struct AddForm {
    name: String,
    #[serde(default)]
    tz: String,
}

#[route(POST "./add")]
pub async fn add(cx: &Cx, Form(f): Form<AddForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let here = href!(page).resolve(cx);
    match pull(cx).create_hub(&f.name, 0, f.tz.trim()).await {
        Ok((d, token)) => {
            let key = pull_domain::new_id();
            if let Ok(mut v) = NEW_TOKENS.lock() {
                v.push((key.clone(), d.name, token, pull_service::now()));
            }
            Ok(topcoat::router::error::see_other(format!("{here}?added={key}")))
        }
        Err(e) => Ok(back(&here, "error", &user_error(e)?)),
    }
}
