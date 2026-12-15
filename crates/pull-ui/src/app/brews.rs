//! Brews: shots and filter brews in one history, grouped by day, newest
//! first. All · Pull (espresso) · Brew (filter).

pub mod brew_id;
pub mod new;

use pull_store::{BrewMode, BrewQuery};
use topcoat::{
    Result,
    context::Cx,
    router::{page, query_params},
    view::{View, view},
};

use crate::ui::{drop_icon, dripper_icon, file_url, guard, icon, mode_glyph, notices, pull};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct Filter {
    pub mode: Option<String>,
    pub bean: Option<String>,
    /// Only this brewer's brews (from Stats).
    pub brewer: Option<String>,
    pub before: Option<String>,
}

/// "3:22 · 250 g · 1:16.7": time, water and the water ratio, what's
/// missing left out.
pub fn brew_figures(s: &pull_store::Brew) -> String {
    let mut parts = vec![pull_domain::brew::clock(s.duration_ds)];
    if let Some(w) = s.water_dg {
        parts.push(format!("{} g", crate::ui::tenths(w).trim_end_matches(".0")));
    }
    if let Some(r) = pull_domain::brew::water_ratio(s.water_dg, s.dose_dg) {
        parts.push(format!("1:{r:.1}"));
    }
    parts.join(" · ")
}

/// Where a list row goes: shots keep their own pages.
pub fn brew_href(s: &pull_store::Brew) -> String {
    if s.is_shot() { format!("/shots/{}", s.id) } else { format!("/brews/{}", s.id) }
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let f = query_params::<Filter>(cx)?.clone();
    let mode = f.mode.as_deref().and_then(BrewMode::parse).unwrap_or_default();
    let mode_key = match mode {
        BrewMode::All => "all",
        BrewMode::Shots => "pull",
        BrewMode::Filter => "brew",
    };
    let tz = p.local_tz().await;
    let before = f.before.as_deref().and_then(|c| c.split_once(':')).and_then(|(w, id)| Some((w.parse().ok()?, id.to_owned())));
    let brews = p.brews(&BrewQuery { mode, bean_id: f.bean.clone(), brewer_id: f.brewer.clone(), before, limit: 100 }).await?;
    let bean = match &f.bean {
        Some(b) => p.bean(b).await.ok(),
        None => None,
    };
    let beans = p.beans_in_order(None, &tz).await?;
    let today = tz.day(pull_service::now());
    let mut days: Vec<(i64, Vec<pull_store::Brew>)> = Vec::new();
    for s in &brews {
        let d = tz.day(s.when());
        match days.last_mut() {
            Some((day, list)) if *day == d => list.push(s.clone()),
            _ => days.push((d, vec![s.clone()])),
        }
    }
    // Name the place only when the shots in view come from more than one.
    let many_sources = {
        let mut seen = std::collections::HashSet::new();
        for s in brews.iter().filter(|s| s.is_shot()) {
            seen.insert(s.device_id.clone().or_else(|| s.source.clone().map(|x| format!("source:{x}"))));
        }
        seen.len() > 1
    };
    let next = (brews.len() == 100).then(|| brews.last().map(|s| format!("{}:{}", s.when(), s.id))).flatten();
    let msg = query_params::<crate::app::Msg>(cx)?.clone();
    let pics: std::collections::HashMap<String, (String, String, bool)> = beans
        .iter()
        .filter_map(|b| match (&b.cutout_id, &b.cutout_sha, &b.cover_id, &b.cover_sha) {
            (Some(i), Some(s), _, _) => Some((b.row.id.clone(), (i.clone(), s.clone(), true))),
            (_, _, Some(i), Some(s)) => Some((b.row.id.clone(), (i.clone(), s.clone(), false))),
            _ => None,
        })
        .collect();
    let bean_amp = f.bean.as_ref().map(|b| format!("&bean={b}")).unwrap_or_default();
    let bean_qm = f.bean.as_ref().map(|b| format!("?bean={b}")).unwrap_or_default();
    let mode_links: Vec<(String, &'static str, bool)> = [("all", "All"), ("pull", "Pull"), ("brew", "Brew")]
        .into_iter()
        .map(|(k, l)| (if k == "all" { format!("/brews{bean_qm}") } else { format!("/brews?mode={k}{bean_amp}") }, l, k == mode_key))
        .collect();
    let new_shot = format!("/shots/new{bean_qm}");
    let new_brew = format!("/brews/new{bean_qm}");
    let all_beans = if mode == BrewMode::All { "/brews".to_owned() } else { format!("/brews?mode={mode_key}") };
    let older = next.as_ref().map(|n| format!("/brews?before={n}{}{bean_amp}", if mode == BrewMode::All { String::new() } else { format!("&mode={mode_key}") }));
    let (unit_one, unit_many) = if mode == BrewMode::Shots { (" shot", " shots") } else { (" brew", " brews") };
    let (empty_title, empty_line) = match mode {
        BrewMode::Shots => ("No shots yet", "Pull one on the machine, or log it with Add shot."),
        BrewMode::Filter => ("No brews yet", "Brew with the app and your scale, or log one with Add brew."),
        BrewMode::All => ("Nothing brewed yet", "Pull a shot or brew a coffee, or log one by hand."),
    };
    let all = mode == BrewMode::All;
    Ok(view! {
        <main id="main">
            <div class="page-head">
                <h1>"Brews"</h1>
                <div class="head-actions">
                    <form method="get" action="/brews" class="filter">
                        if mode != BrewMode::All { <input type="hidden" name="mode" value=(mode_key)> }
                        <label class="visually-hidden" for="bean-filter">"Bean"</label>
                        <select class="pick" id="bean-filter" name="bean" data-autosubmit="" data-search="Search beans">
                            <option value="">"All beans"</option>
                            for b in &beans {
                                <option value=(&b.row.id) selected=(f.bean.as_deref() == Some(b.row.id.as_str())) data-secondary=(b.roaster_name.clone().unwrap_or_default())>(&b.row.name)</option>
                            }
                        </select>
                        <noscript><button class="pill small" type="submit">icon(name: "search") "Filter"</button></noscript>
                    </form>
                    if mode != BrewMode::Filter {
                        <a class="pill main" href=(&new_shot) aria-label="Add a shot">icon(name: if all { "shots" } else { "plus" }) <span class="lbl">"Add shot"</span></a>
                    }
                    if mode != BrewMode::Shots {
                        <a class=(if all { "pill" } else { "pill main" }) href=(&new_brew) aria-label="Add a brew">icon(name: if all { "dripper" } else { "plus" }) <span class="lbl">"Add brew"</span></a>
                    }
                </div>
            </div>
            <nav class="seg mode-switch" aria-label="Which brews">
                for (href, l, on) in &mode_links {
                    <a href=(href) aria-current=(on.then_some("page"))>(*l)</a>
                }
            </nav>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if bean.is_some() {
                <p class="secondary sub"><a href=(&all_beans)>"Show all beans"</a></p>
            }
            if brews.is_empty() {
                crate::ui::empty_state(art: crate::ui::EMPTY_CUP, title: empty_title, line: empty_line)
            }
            <div id="shot-days">
            for (day, list) in &days {
                <section class="day" aria-labelledby=(format!("d{day}"))>
                    <h2 class="day-head" id=(format!("d{day}"))>
                        crate::dates::when(d: crate::dates::Dated::day(*day, today))
                        <span class="n">" · " (list.len()) (if list.len() == 1 { unit_one } else { unit_many })</span>
                    </h2>
                    <div class="card list-card shots">
                        for s in list {
                            <a class="row-item shot" href=(brew_href(s)) data-menu=(format!("{} · {}", s.bean_name.clone().unwrap_or_else(|| if s.is_shot() { "Shot".into() } else { "Brew".into() }), crate::dates::clock_text(&tz, s.when())))>
                                <template>
                                    if s.is_shot() {
                                        <a href=(format!("/shots/{}/edit", s.id))>icon(name: "edit") "Edit"</a>
                                        if let Some(b) = &s.bean_id {
                                            <a href=(format!("/beans/{b}"))>icon(name: "beans") "Open the bean"</a>
                                            <a href=(format!("/shots/new?bean={b}"))>icon(name: "plus") "Add a shot of this bean"</a>
                                        }
                                        <form method="post" action=(format!("/shots/{}/delete", s.id))>
                                            <button class="danger" type="submit">icon(name: "trash") "Delete"</button>
                                        </form>
                                    } else {
                                        <a href=(format!("/brews/{}/edit", s.id))>icon(name: "edit") "Edit"</a>
                                        if let Some(b) = &s.bean_id {
                                            <a href=(format!("/beans/{b}"))>icon(name: "beans") "Open the bean"</a>
                                            <a href=(format!("/brews/new?bean={b}"))>icon(name: "plus") "Add a brew of this bean"</a>
                                        }
                                        <form method="post" action=(format!("/brews/{}/delete", s.id))>
                                            <button class="danger" type="submit">icon(name: "trash") "Delete"</button>
                                        </form>
                                    }
                                </template>
                                <span class="thumb">
                                    if let Some((i, sha, cut)) = s.bean_id.as_ref().and_then(|b| pics.get(b)) {
                                        <img class=(if *cut { "cutout" } else { "photo" }) src=(file_url(i, sha, if *cut { "hub" } else { "thumb" })) alt="" loading="lazy">
                                    } else if s.is_shot() {
                                        drop_icon(class: "drop faint")
                                    } else {
                                        dripper_icon(class: "dripper faint")
                                    }
                                </span>
                                <span class="lines">
                                    <span class="l1">(s.bean_name.clone().unwrap_or_else(|| "No bean".into()))</span>
                                    <span class="l2">crate::dates::when(d: crate::dates::Dated::clock(&tz, s.when()))
                                        if s.is_shot() {
                                            if many_sources {
                                                if let Some(n) = &s.device_name { " · " (n) } else if s.source.is_none() { " · by hand" }
                                            }
                                        } else if let Some(w) = &s.brewer_name {
                                            " · " (w)
                                        } else {
                                            " · " (pull_domain::brew::Method::parse(&s.method).map(|m| m.label()).unwrap_or("Brew"))
                                        }
                                    </span>
                                    <span class="l3 nums">
                                        if all { mode_glyph(shot: s.is_shot()) }
                                        (if s.is_shot() { crate::app::shots::shot_figures(s) } else { brew_figures(s) })
                                    </span>
                                </span>
                                if let Some(r) = s.rating { <span class="end rating" role="img" aria-label=(format!("Rating {r} of 5"))>(r) "/5"</span> }
                            </a>
                        }
                    </div>
                </section>
            }
            </div>
            if let Some(o) = &older {
                <p class="more"><a class="pill" href=(o)>icon(name: "down") (if mode == BrewMode::Shots { "Older shots" } else { "Older brews" })</a></p>
            }
        </main>
    })
}
