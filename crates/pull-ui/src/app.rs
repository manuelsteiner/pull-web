//! Route tree: `app` is `/`.

pub mod beans;
pub mod hubs;
pub mod login;
pub mod logout;
pub mod setup;
pub mod shots;

use pull_service::Pull;
use topcoat::{
    Result,
    context::Cx,
    cookie::CookieLayer,
    router::{BodyLimit, Router, Slot, href, layout, module_router, page, query_params},
    session::SessionTokenStore,
    view::{View, view},
};

use crate::{
    session_store::PullCookieStore,
    ui::{bag_meta, drop_icon, file_url, guard, notices, pull},
};

/// The web pages as a Topcoat router (served as Axum's fallback).
pub fn router(pull: Pull, secure_cookies: bool) -> Router {
    module_router!()
        .layer(CookieLayer::new())
        .with(pull)
        .with(SessionTokenStore::new(PullCookieStore { secure: secure_cookies }))
        .with(BodyLimit::max(64 * 1024 * 1024))
        .build()
}

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct Msg {
    pub saved: Option<String>,
    pub error: Option<String>,
}

#[layout]
async fn root(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let signed_in = match crate::ui::session_hash(cx).await? {
        Some(h) => pull(cx).session_valid(&h).await?,
        None => false,
    };
    let beans_current = href!(home).is_current(cx) || href!(beans::new::page).is_current(cx);
    let shots_current = href!(shots::page).is_current(cx);
    let hubs_current = href!(hubs::page).is_current(cx);
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
                <meta name="color-scheme" content="dark light">
                <meta name="theme-color" content="#000000">
                <title>"PULL"</title>
                <link rel="icon" href="/static/drop.svg" type="image/svg+xml">
                <link rel="stylesheet" href="/static/pull.css">
                <script src="/static/theme.js"></script>
                <script src="/static/pull.js" defer=""></script>
            </head>
            <body>
                <a class="skip" href="#main">"Skip to content"</a>
                if signed_in {
                    <header class="top">
                        <div class="top-in">
                            <a class="logo" href=(href!(home)) aria-label="PULL, beans">
                                drop_icon(class: "drop")
                                <span class="word">"PULL"</span>
                            </a>
                            <nav class="nav" aria-label="Main">
                                <a href=(href!(home)) aria-current=(beans_current.then_some("page"))>"Beans"</a>
                                <a href=(href!(shots::page)) aria-current=(shots_current.then_some("page"))>"Shots"</a>
                                <a href=(href!(hubs::page)) aria-current=(hubs_current.then_some("page"))>"Hubs"</a>
                            </nav>
                            <div class="top-right">
                                <div class="status" role="status" aria-live="polite" id="status"></div>
                                <button class="theme-btn" type="button" id="theme" aria-label="Appearance: Auto"></button>
                                <form class="inline" method="post" action=(href!(logout::logout))>
                                    <button class="link-btn" type="submit">"Sign out"</button>
                                </form>
                            </div>
                        </div>
                    </header>
                }
                (slot)
            </body>
        </html>
    })
}

/// Beans: the bags on the hub, newest first; archived ones folded away.
#[page]
async fn home(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let tz = p.local_tz().await;
    let active = p.beans(Some(false)).await?;
    let archived = p.beans(Some(true)).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    Ok(view! {
        <main id="main">
            <div class="page-head">
                <h1>"Beans"</h1>
                <span class="grow"></span>
                <a class="pill main" href=(href!(beans::new::page))>"Add bag"</a>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if active.is_empty() {
                <div class="empty">
                    drop_icon(class: "drop faint")
                    <p>"No bags yet."</p>
                </div>
            } else {
                <div class="beans">
                    for b in &active {
                        bean_card(bean: b, meta: bag_meta(&tz, b))
                    }
                </div>
            }
            if !archived.is_empty() {
                <details class="archived-list">
                    <summary>"Archived (" (archived.len()) ")"</summary>
                    <div class="beans">
                        for b in &archived {
                            bean_card(bean: b, meta: bag_meta(&tz, b))
                        }
                    </div>
                </details>
            }
        </main>
    })
}

#[topcoat::view::component]
async fn bean_card(cx: &Cx, bean: &pull_store::Bean, meta: String) -> Result<impl View> {
    let b = bean;
    let link = href!(beans::bean_id::page, beans::bean_id: b.row.id.clone());
    Ok(view! {
        <a class=(if b.row.archived_at.is_some() { "card bean archived" } else { "card bean" }) href=(link)>
            <div class="img">
                if let (Some(id), Some(sha)) = (&b.cutout_id, &b.cutout_sha) {
                    <img class="cutout" src=(file_url(id, sha, "large")) alt=(format!("{} bag", b.row.name)) loading="lazy">
                } else if let (Some(id), Some(sha)) = (&b.cover_id, &b.cover_sha) {
                    <img class="photo" src=(file_url(id, sha, "thumb")) alt=(format!("{} photo", b.row.name)) loading="lazy">
                } else {
                    drop_icon(class: "drop faint")
                }
            </div>
            <div class="body">
                if b.shots == 0 && b.row.archived_at.is_none() {
                    <span class="tag">"New bag"</span>
                }
                <div class="row1">
                    <span class="name">(&b.row.name)</span>
                    <span class="num-unit mid"><span class="n">(b.row.target_g)</span><span class="unit">"g"</span></span>
                </div>
                if let Some(r) = &b.roaster_name {
                    <span class="meta">(r)</span>
                }
                if !b.row.origin.is_empty() {
                    <span class="meta">(&b.row.origin)</span>
                }
                if !meta.is_empty() {
                    <span class="meta">(&meta)</span>
                }
                if let Some(g) = &b.last_grind {
                    <span class="meta dim grind">"grind " (g)</span>
                }
            </div>
        </a>
    })
}
