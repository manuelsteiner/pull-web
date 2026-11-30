//! One log upload from a hub, as text, with a download.

use base64::{Engine, engine::general_purpose::STANDARD as B64};
use topcoat::{
    Result,
    context::Cx,
    router::{error::SeeOther, module_param, page, route},
    view::{View, view},
};

use crate::{
    app::settings::hubs::hub_id::hub_id,
    ui::{back, date_label, guard, hm, icon, pull},
};

module_param!(pub log_id: String else bad_request);

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let hub = hub_id(cx)?.clone();
    let id = log_id(cx)?.clone();
    let Some((log, text)) = p.store().hub_log(&id).await? else { return Err(topcoat::router::error::not_found().into()) };
    if log.hub_id != hub {
        return Err(topcoat::router::error::not_found().into());
    }
    p.store().mark_hub_log_seen(&id).await?;
    let h = p.store().hub(&hub).await?;
    let tz = p.local_tz().await;
    let version = match log.build {
        Some(b) => p.firmware().await?.releases.into_iter().find(|r| r.product == "hub" && r.build == b).map(|r| r.version).or_else(|| pull_domain::firmware::version_from_build(b)),
        None => None,
    };
    let file = format!("{}-{}-{}.log", h.name.to_lowercase().replace(' ', "-"), log.reason, log.created_at);
    let href = format!("data:text/plain;charset=utf-8;base64,{}", B64.encode(text.as_bytes()));
    Ok(view! {
        <main id="main" class="wide-page">
            <a class="back" href=(format!("/settings/hubs/{hub}"))>icon(name: "back") (&h.name)</a>
            <div class="page-head">
                <h1>(match log.reason.as_str() { "crash" => "Crash log".to_owned(), "request" => "Log".to_owned(), other => format!("Log: {other}") })</h1>
                <div class="head-actions">
                    <a class="pill" href=(href) download=(file)>icon(name: "download") <span class="lbl">"Download"</span></a>
                    <form method="post" action=(format!("/settings/hubs/{hub}/logs/{id}/delete"))>
                        <button class="pill danger" type="submit">icon(name: "trash") <span class="lbl">"Delete"</span></button>
                    </form>
                </div>
            </div>
            <p class="secondary">
                (date_label(&tz, log.created_at)) ", " (hm(&tz, log.created_at))
                if let Some(v) = &version { " · " (v) }
                if let Some(u) = log.uptime_ms { " · up " (uptime(u)) }
                " · " (kb(log.size))
            </p>
            <pre class="log">(text)</pre>
        </main>
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let hub = hub_id(cx)?.clone();
    let id = log_id(cx)?.clone();
    Ok(match pull(cx).store().delete_hub_log(&hub, &id).await? {
        Some(t) => crate::ui::undoable(&format!("/settings/hubs/{hub}"), &t),
        None => back(&format!("/settings/hubs/{hub}"), "error", "That log is gone already."),
    })
}

pub fn kb(bytes: i64) -> String {
    if bytes < 1024 { format!("{bytes} B") } else { format!("{:.1} KB", bytes as f64 / 1024.0) }
}

pub fn uptime(ms: i64) -> String {
    let s = ms / 1000;
    match s {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", s / 60),
        s if s < 86400 => format!("{} h {} min", s / 3600, (s % 3600) / 60),
        s => format!("{} d {} h", s / 86400, (s % 86400) / 3600),
    }
}
