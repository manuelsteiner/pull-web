//! Route tree: `app` is `/`.

pub mod account;
pub mod beans;
pub mod brews;
pub mod login;
pub mod logout;
pub mod oauth;
pub mod oidc;
pub mod passkeys;
pub mod push;
pub mod settings;
pub mod setup;
pub mod stats;
pub mod undo;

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
    ui::{drop_icon, file_url, guard, icon, notices, pull},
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
    /// A trash entry the page offers to undo (see `undo`).
    pub undo: Option<String>,
}

/// Which main section a path belongs to (for the navigation).
fn section(path: &str) -> &'static str {
    if path.starts_with("/brews") {
        "shots"
    } else if path.starts_with("/stats") {
        "stats"
    } else if path.starts_with("/settings") {
        "settings"
    } else if path.starts_with("/account") {
        "account"
    } else if path.starts_with("/oauth") {
        ""
    } else {
        "beans"
    }
}

#[layout]
async fn root(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let signed_in = match crate::ui::session_hash(cx).await? {
        Some(h) => pull(cx).session_valid(&h).await?,
        None => false,
    };
    let current = section(topcoat::router::request::uri(cx).path());
    let initial = if signed_in { pull(cx).owner_name().await?.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() } else { String::new() };
    let path = topcoat::router::request::uri(cx).path().to_owned();
    let undo = match (signed_in, query_params::<Msg>(cx).ok().and_then(|m| m.undo.clone())) {
        (true, Some(id)) => pull(cx).trashed(&id).await.ok(),
        _ => None,
    };
    let items: [(&'static str, &'static str, &'static str); 4] = [("beans", "Beans", "/"), ("shots", "Brews", "/brews"), ("stats", "Stats", "/stats"), ("settings", "Settings", "/settings")];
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
                <link rel="manifest" href="/manifest.webmanifest">
                <link rel="apple-touch-icon" href="/static/icon-180.png">
                <meta name="apple-mobile-web-app-capable" content="yes">
                <meta name="apple-mobile-web-app-status-bar-style" content="black">
                <meta name="apple-mobile-web-app-title" content="PULL">
                <link rel="stylesheet" href=(asset_url("pull.css", CSS_HASH))>
                <script src=(asset_url("theme.js", THEME_HASH))></script>
                <script src=(asset_url("pull.js", JS_HASH)) defer=""></script>
            </head>
            <body class=(if signed_in { "app" } else { "bare" })>
                <a class="skip" href="#main">"Skip to content"</a>
                if signed_in {
                    <header class="top">
                        <div class="top-in">
                            <a class="logo" href="/" aria-label="PULL">
                                drop_icon(class: "drop")
                                <span class="word">"PULL"</span>
                            </a>
                            <nav class="nav" aria-label="Main">
                                for (key, label, path) in items {
                                    <a href=(path) aria-current=((current == key).then_some("page"))>
                                        crate::ui::nav_icon(name: key)
                                        <span>(label)</span>
                                    </a>
                                }
                            </nav>
                            <div class="top-right">
                                <div class="status" role="status" aria-live="polite" id="status"></div>
                                <a class="avatar" href="/account" aria-label="Account" title="Account" aria-current=((current == "account").then_some("page"))>(&initial)</a>
                            </div>
                        </div>
                    </header>
                }
                (slot)
                if let Some(t) = &undo {
                    <div class="toast undo-toast" role="status" data-undo="">
                        <span>(if t.kind == "rest_windows" { "Back to the suggested values".to_string() } else { format!("{} deleted", t.label) })</span>
                        <form method="post" action="/undo">
                            <input type="hidden" name="id" value=(&t.id)>
                            <input type="hidden" name="back" value=(&path)>
                            <button class="undo-btn" type="submit">icon(name: "undo") "Undo"</button>
                        </form>
                    </div>
                }
            </body>
        </html>
    })
}

/// Beans: the open bags (last used first, a shot or a brew), then the new
/// ones (readiest first; `pull_domain::lineup`), in one list; finished ones folded away,
/// finished last first.
#[page]
async fn home(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let tz = p.local_tz().await;
    let active = p.beans_by_use(Some(false), &tz).await?;
    let archived = p.beans_by_use(Some(true), &tz).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let today = tz.day(pull_service::now());
    let cards: Vec<(pull_store::Bean, (String, Option<&'static str>))> = active.into_iter().map(|b| { let m = crate::ui::bean_status(&b, today); (b, m) }).collect();
    let old: Vec<(pull_store::Bean, (String, Option<&'static str>))> = archived.into_iter().map(|b| { let m = crate::ui::bean_status(&b, today); (b, m) }).collect();
    Ok(view! {
        <main id="main">
            <div class="page-head">
                <h1>"Beans"</h1>
                <div class="head-actions">
                    <a class="pill main" href=(href!(beans::new::page))>icon(name: "plus") <span class="lbl">"Add bag"</span></a>
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if cards.is_empty() {
                crate::ui::empty_state(art: crate::ui::EMPTY_BAG, title: "No bags yet", line: "Add your first bag with Add bag.")
            } else {
                <div class="card list-card beans">
                    for (b, meta) in &cards {
                        bean_row(bean: b, status: meta.clone())
                    }
                </div>
            }
            // Finished bags fold away; with bags open but none finished yet,
            // the fold says where they'll go.
            if !old.is_empty() || !cards.is_empty() {
                <details class="archived-list">
                    <summary>icon(name: "down") "Finished" if !old.is_empty() { " (" (old.len()) ")" }</summary>
                    if old.is_empty() {
                        crate::ui::empty_state(art: crate::ui::EMPTY_BAG, title: "No archived beans", line: "Finished bags land here when you archive them.")
                    } else {
                        <div class="card list-card beans">
                            for (b, meta) in &old {
                                bean_row(bean: b, status: meta.clone())
                            }
                        </div>
                    }
                </details>
            }
        </main>
    })
}

/// One bag in the list, as the app's bean row: the artwork, the name,
/// roaster · origin, where it is in its window, and the target on the right.
#[topcoat::view::component]
async fn bean_row(cx: &Cx, bean: &pull_store::Bean, status: (String, Option<&'static str>)) -> Result<impl View> {
    let b = bean.clone();
    let link = format!("/beans/{}", b.row.id);
    let (label, dot) = status;
    let is_new = b.shots + b.brews == 0 && b.row.archived_at.is_none();
    // Grams left in an open bag (the bag page's "Left"): the same for a
    // filter bag as an espresso one. Nothing without a bag size.
    let left = b.row.archived_at.is_none().then(|| b.left().grams_left_dg).flatten();
    // How full the bag is, 0–100, for the fill bar (under the grams on a
    // phone row, along the art's bottom edge on a card); "low" at 15% or less.
    let fill = left.zip(b.row.bag_g.filter(|g| *g > 0)).map(|(l, g)| (l * 10 / g).clamp(0, 100));
    let low = fill.is_some_and(|p| p <= 15);
    Ok(view! {
        <a class=(if b.row.archived_at.is_some() { "row-item bean archived" } else if is_new { "row-item bean is-new" } else { "row-item bean" }) href=(link) data-menu=(b.row.name.clone())>
            <template>
                <a href=(format!("/beans/{}/edit", b.row.id))>icon(name: "edit") "Edit"</a>
                <a href=(format!("/brews/new?bean={}", b.row.id))>icon(name: "plus") "Add a brew"</a>
                <a href=(format!("/brews?bean={}", b.row.id))>icon(name: "shots") "Brews"</a>
                <form method="post" action=(format!("/beans/{}/archive", b.row.id))>
                    <input type="hidden" name="archived" value=(if b.row.archived_at.is_some() { "0" } else { "1" })>
                    if b.row.archived_at.is_some() {
                        <button type="submit">icon(name: "unarchive") "In use again"</button>
                    } else {
                        <button type="submit">icon(name: "archive") "Finished"</button>
                    }
                </form>
            </template>
            // A bag not started yet stands out at a glance: "New" in the
            // phone row's top-right corner, "New bag" over the gallery
            // card's art.
            if is_new {
                <span class="new-pill">"New"<span class="wide-only">" bag"</span></span>
            }
            <span class="thumb" style=(format!("view-transition-name: bag-{}", b.row.id))>
                if let (Some(id), Some(sha)) = (&b.cutout_id, &b.cutout_sha) {
                    <img class="cutout" src=(file_url(id, sha, "hub")) srcset=(format!("{} 132w, {} 1600w", file_url(id, sha, "hub"), file_url(id, sha, "large"))) sizes="(min-width: 600px) 280px, 52px" alt="" loading="lazy">
                } else if let (Some(id), Some(sha)) = (&b.cover_id, &b.cover_sha) {
                    <img class="photo" src=(file_url(id, sha, "thumb")) alt="" loading="lazy">
                } else {
                    drop_icon(class: "drop faint")
                }
                if let Some(p) = fill {
                    <span class=(if low { "fill low" } else { "fill" }) aria-hidden="true"><i style=(format!("width: {p}%"))></i></span>
                }
            </span>
            <span class="lines">
                <span class="l1">(&b.row.name)</span>
                if b.roaster_name.is_some() || !b.row.origin_line().is_empty() {
                    <span class="l2">
                        (b.roaster_name.clone().unwrap_or_default())
                        if b.roaster_name.is_some() && !b.row.origin_line().is_empty() { " · " }
                        (b.row.origin_line())
                    </span>
                }
                if !label.is_empty() {
                    <span class="l3">if let Some(d) = dot { <span class=(d) aria-hidden="true"></span> } (&label)</span>
                }
            </span>
            if let Some(g) = left {
                <span class=(if low { "end left low" } else { "end left" })>
                    <span class="g">(g / 10) " g"</span>
                    if let Some(p) = fill {
                        <span class="meter" aria-hidden="true"><i style=(format!("width: {p}%"))></i></span>
                    }
                </span>
            }
        </a>
    })
}

/// FNV-1a over the embedded file, so each build's assets get their own URL
/// and a browser never keeps last deploy's stylesheet.
const fn fnv(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < b.len() {
        h ^= b[i] as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    h
}

const CSS_HASH: u64 = fnv(include_bytes!("../../../static/pull.css"));
const JS_HASH: u64 = fnv(include_bytes!("../../../static/pull.js"));
const THEME_HASH: u64 = fnv(include_bytes!("../../../static/theme.js"));

fn asset_url(file: &str, hash: u64) -> String {
    format!("/static/{file}?v={:08x}", hash as u32)
}

/// The stylesheet and theme script, for pages rendered outside Topcoat
/// (pull-server's confirm step).
pub fn css_url() -> String {
    asset_url("pull.css", CSS_HASH)
}

pub fn theme_url() -> String {
    asset_url("theme.js", THEME_HASH)
}
