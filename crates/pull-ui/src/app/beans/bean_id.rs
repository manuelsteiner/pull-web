//! One bag: what it is, how its shots went, how it looks on the hub.
//! Editing is on `./edit`; the actions here are small and reversible.

pub mod edit;

use pull_store::Brew;
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::{Form, multipart::Multipart},
        error::{SeeOther, see_other},
        module_param, page, query_params, route,
    },
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, drops, file_url, guard, icon, notices, pull, quick_rating, tenths, user_error},
};

module_param!(pub bean_id: String else bad_request);

pub fn view_path(id: &str) -> String {
    format!("/beans/{id}")
}

pub fn edit_path(id: &str) -> String {
    format!("/beans/{id}/edit")
}

/// The cutout as the hub shows it (fitted into 132 × 112, never upscaled,
/// aspect kept), at the preview's half size.
fn hub_half(c: &pull_store::Image) -> (String, String) {
    let (w, h) = (c.width.max(1) as f64, c.height.max(1) as f64);
    let s = (132.0 / w).min(112.0 / h).min(1.0);
    (format!("{:.1}", w * s / 2.0), format!("{:.1}", h * s / 2.0))
}

/// The hub's ready screen at half size, dark and light, with the bag morph.
#[topcoat::view::component]
pub async fn hub_preview(cx: &Cx, name: String, origin: String, target_g: i64, tag: &'static str, cutout: Option<pull_store::Image>) -> Result<impl View> {
    let has_bag = cutout.is_some();
    Ok(view! {
        <div class="hub-previews">
            for theme in ["dark", "light"] {
                <figure class="hub-preview">
                    hub_screen(light: theme == "light", name: name.clone(), origin: origin.clone(), target_g: Some(target_g), tag: tag.to_owned(), cutout: cutout.clone())
                    <figcaption class="tag">(if theme == "light" { "Light" } else { "Dark" })</figcaption>
                </figure>
            }
        </div>
        if has_bag {
            <button class="pill small" type="button" data-play="">icon(name: "play") "Play"</button>
        }
    })
}

/// One ready screen at half size. `target_g: None`: no bean picked.
#[topcoat::view::component]
pub async fn hub_screen(cx: &Cx, light: bool, name: String, origin: String, target_g: Option<i64>, tag: String, cutout: Option<pull_store::Image>) -> Result<impl View> {
    Ok(view! {
        <div class=(if light { "hub-screen light" } else { "hub-screen" })>
            <div class="col">
                <div class="htag">(tag)</div>
                <div class="hname" data-preview-out="name">(&name)</div>
                <div class="horigin" data-preview-out="origin">(&origin)</div>
                <div class=(if cutout.is_some() { "slot has-bag" } else { "slot" })>
                    if let Some(c) = &cutout {
                        <img src=(file_url(&c.id, &c.sha256, "hub")) alt="" width=(hub_half(c).0) height=(hub_half(c).1)>
                    }
                    if let Some(t) = target_g {
                        <span class="grams"><span class="n" data-preview-out="target">(t)</span><span class="unit">"g"</span></span>
                    }
                </div>
            </div>
            <div class="hhint">"Move paddle or hold to start"</div>
        </div>
    })
}

/// Shot (or filter brew) time over the bag's shots (oldest left). One
/// series: no legend; the list under it is the table view. Filter brews
/// read in minutes ("3:08").
#[topcoat::view::component]
async fn time_chart(cx: &Cx, shots: Vec<Brew>, tz: pull_domain::tz::Tz, filter: bool) -> Result<impl View> {
    let clock = |secs: f64| pull_domain::brew::clock((secs * 10.0).round() as i64);
    // Grid and line in an SVG stretched to the plot (strokes don't scale);
    // dots and labels are HTML placed in percent, so text keeps its size.
    let pts: Vec<Brew> = shots.into_iter().rev().collect();
    let secs: Vec<f64> = pts.iter().map(|s| s.duration_ds as f64 / 10.0).collect();
    let lo = (secs.iter().cloned().fold(f64::MAX, f64::min) - 2.0).floor().max(0.0);
    let hi = (secs.iter().cloned().fold(f64::MIN, f64::max) + 2.0).ceil();
    let (lo, hi) = if hi - lo < 6.0 { ((lo - 2.0).max(0.0), hi + 2.0) } else { (lo, hi) };
    // Filter: 5 s around the brews, at least 45 s; lines on quarter minutes inside.
    let (lo, hi) = if filter { filter_range(&secs) } else { (lo, hi) };
    let n = pts.len().max(1);
    let x = move |i: usize| if n == 1 { 50.0 } else { 2.0 + 96.0 * i as f64 / (n - 1) as f64 };
    let y = move |v: f64| 100.0 * (1.0 - (v - lo) / (hi - lo));
    let step = if filter { filter_step(lo, hi) } else { ((hi - lo) / 3.0).ceil().max(1.0) };
    let mut ticks: Vec<(f64, String)> = Vec::new();
    let mut v = (lo / step).ceil() * step;
    while v <= hi {
        ticks.push((y(v), if filter { clock(v) } else { format!("{v:.0}") }));
        v += step;
    }
    let line: String = secs.iter().enumerate().map(|(i, s)| format!("{}{:.2},{:.2}", if i == 0 { "M" } else { "L" }, x(i), y(*s))).collect();
    let first = pts.first().map(|s| crate::dates::Dated::on(&tz, s.when()).text).unwrap_or_default();
    let last = pts.last().map(|s| crate::dates::Dated::on(&tz, s.when()).text).unwrap_or_default();
    let dots: Vec<(String, String)> = pts
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let label = if filter {
                format!(
                    "{}: {}{}",
                    crate::dates::Dated::at(&tz, s.when()).text,
                    pull_domain::brew::clock(s.duration_ds),
                    s.water_dg.map(|w| format!(", {} g", crate::app::brews::brew_id::grams(w))).unwrap_or_default()
                )
            } else {
                format!("{}: {} s{}", crate::dates::Dated::at(&tz, s.when()).text, tenths(s.duration_ds), s.yield_dg.map(|y| format!(", {} g", tenths(y))).unwrap_or_default())
            };
            (format!("left:{:.2}%;top:{:.2}%", x(i), y(s.duration_ds as f64 / 10.0)), label)
        })
        .collect();
    let (title, sub, what) = if filter { ("Time per brew", "in minutes", "brews") } else { ("Time per shot", "in seconds", "shots") };
    let aria = format!("{title}, {} {what}, from {} to {}", pts.len(), first, last);
    Ok(view! {
        <figure class="chart" role="img" aria-label=(aria)>
            <figcaption><span class="chart-title">(title)</span>" " <span class="dim">(sub)</span></figcaption>
            <div class="plot">
                <div class="yaxis" aria-hidden="true">
                    for (ty, tl) in &ticks { <span style=(format!("top:{ty:.2}%"))>(tl)</span> }
                </div>
                <div class="area">
                    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        for (ty, _) in &ticks { <line class="grid" x1="0" x2="100" y1=(*ty) y2=(*ty)></line> }
                        <path class="series" d=(line)></path>
                    </svg>
                    for (style, label) in &dots {
                        <span class="pt" style=(style) tabindex="0" data-tip=(label) aria-label=(label)><span class="dot"></span></span>
                    }
                </div>
            </div>
            <div class="xaxis" aria-hidden="true"><span>(&first)</span><span>(&last)</span></div>
        </figure>
    })
}

/// Grind against shot time, one dot per shot with a numeric grind. One
/// series: no legend; the day table and the shot list are the table view.
/// Filter: total brew time (in minutes) against grind, for brews of one
/// brewer, recipe and grinder; `drawdowns` (id, 0.1 s) go in the tips.
#[topcoat::view::component]
async fn grind_chart(cx: &Cx, shots: Vec<Brew>, tz: pull_domain::tz::Tz, grinder: Option<String>, filter: bool, drawdowns: Vec<(String, i64)>) -> Result<impl View> {
    let clock = |secs: f64| pull_domain::brew::clock((secs * 10.0).round() as i64);
    let pts: Vec<(f64, f64, String)> = {
        shots
            .iter()
            .filter_map(|s| {
                let g = pull_service::grind_number(&s.grind)?;
                let t = s.duration_ds as f64 / 10.0;
                let day = crate::dates::Dated::on(&tz, s.when()).text;
                let tip = if filter {
                    let dd = drawdowns.iter().find(|d| d.0 == s.id).map(|d| format!(", drawdown {}", pull_domain::brew::clock(d.1))).unwrap_or_default();
                    format!("Grind {}: {}{dd}, {day}", s.grind.trim(), pull_domain::brew::clock(s.duration_ds))
                } else {
                    format!("Grind {}: {} s, {day}", s.grind.trim(), tenths(s.duration_ds))
                };
                Some((g, t, tip))
            })
            .collect()
    };
    let (glo, ghi) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let pad = ((ghi - glo) * 0.1).max(0.5);
    let (glo, ghi) = (glo - pad, ghi + pad);
    let (tlo, thi) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let (tlo, thi) = ((tlo - 2.0).floor().max(0.0), (thi + 2.0).ceil());
    let (tlo, thi) = if thi - tlo < 6.0 { ((tlo - 2.0).max(0.0), thi + 2.0) } else { (tlo, thi) };
    let (tlo, thi) = if filter { filter_range(&pts.iter().map(|p| p.1).collect::<Vec<_>>()) } else { (tlo, thi) };
    let x = move |g: f64| 2.0 + 96.0 * (g - glo) / (ghi - glo);
    let y = move |v: f64| 100.0 * (1.0 - (v - tlo) / (thi - tlo));
    let ystep = if filter { filter_step(tlo, thi) } else { ((thi - tlo) / 3.0).ceil().max(1.0) };
    let mut yticks: Vec<(f64, String)> = Vec::new();
    let mut v = (tlo / ystep).ceil() * ystep;
    while v <= thi {
        yticks.push((y(v), if filter { clock(v) } else { format!("{v:.0}") }));
        v += ystep;
    }
    // About four grind ticks on a 0.1 / 0.5 / 1 / 2 / 5 step.
    let raw = (ghi - glo) / 4.0;
    let gstep = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|s| *s >= raw).unwrap_or(10.0);
    let mut xticks: Vec<(f64, String)> = Vec::new();
    let mut g = (glo / gstep).ceil() * gstep;
    while g <= ghi {
        xticks.push((x(g), if gstep < 1.0 { format!("{g:.1}") } else { format!("{g:.0}") }));
        g += gstep;
    }
    let dots: Vec<(String, String)> = pts.iter().map(|(g, t, l)| (format!("left:{:.2}%;top:{:.2}%", x(*g), y(*t)), l.clone())).collect();
    let (sub, aria) = if filter {
        ("total time by grind setting", format!("Grind against brew time, {} brews", pts.len()))
    } else {
        ("seconds by grind setting", format!("Grind against shot time, {} shots", pts.len()))
    };
    Ok(view! {
        <figure class="chart scatter" role="img" aria-label=(aria)>
            <figcaption><span class="chart-title">"Grind and time"</span>" " <span class="dim">(sub) if let Some(g) = &grinder { " · " (g) }</span></figcaption>
            <div class="plot">
                <div class="yaxis" aria-hidden="true">
                    for (ty, tl) in &yticks { <span style=(format!("top:{ty:.2}%"))>(tl)</span> }
                </div>
                <div class="area">
                    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        for (ty, _) in &yticks { <line class="grid" x1="0" x2="100" y1=(*ty) y2=(*ty)></line> }
                    </svg>
                    for (style, label) in &dots {
                        <span class="pt" style=(style) tabindex="0" data-tip=(label) aria-label=(label)><span class="dot"></span></span>
                    }
                </div>
            </div>
            <div class="xaxis ticks" aria-hidden="true">
                for (tx, tl) in &xticks { <span style=(format!("left:{tx:.2}%"))>(tl)</span> }
            </div>
        </figure>
    })
}

/// A filter time axis: 5 s around the brews, at least 45 s wide (grown on
/// both sides), so the grid lines fall inside, as on the espresso charts.
fn filter_range(secs: &[f64]) -> (f64, f64) {
    let lo = secs.iter().cloned().fold(f64::MAX, f64::min) - 5.0;
    let hi = secs.iter().cloned().fold(f64::MIN, f64::max) + 5.0;
    let grow = (45.0 - (hi - lo)).max(0.0) / 2.0;
    ((lo - grow).max(0.0), hi + grow)
}

/// Lines every quarter, half or whole minute: about three of them.
fn filter_step(lo: f64, hi: f64) -> f64 {
    [15.0, 30.0, 60.0, 120.0, 300.0].into_iter().find(|s| (hi - lo) / s <= 4.0).unwrap_or(300.0)
}

fn fmt_time(v: Option<f64>) -> String {
    v.map(|t| format!("{t:.1} s")).unwrap_or_else(|| "–".into())
}

fn fmt_ratio(v: Option<f64>) -> String {
    v.map(|r| format!("1:{r:.1}")).unwrap_or_else(|| "–".into())
}

fn fmt_rating(s: &pull_service::Summary) -> String {
    s.rating.map(|r| format!("{r:.1}")).unwrap_or_else(|| "–".into())
}

fn fmt_grind(s: &pull_service::Summary) -> String {
    match s.grind {
        Some((a, b)) if (a - b).abs() < 1e-9 => format!("{a}"),
        Some((a, b)) => format!("{a}–{b}"),
        None => "–".into(),
    }
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = bean_id(cx)?.clone();
    let b = match p.bean(&id).await {
        Ok(b) => b,
        Err(pull_service::Error::NotFound) => return Err(topcoat::router::error::not_found().into()),
        Err(e) => return Err(e.into()),
    };
    let tz = p.local_tz().await;
    let images = p.images(&id).await?;
    let photos: Vec<pull_store::Image> = images.iter().filter(|i| i.role == "photo").cloned().collect();
    let cutout: Option<pull_store::Image> = images.iter().find(|i| i.role == "cutout").cloned();
    let stats = p.bean_stats(&b, &tz).await?;
    let shots: Vec<Brew> = stats.shots.iter().take(30).cloned().collect();
    // One grind chart per grinder: settings only compare on the same grinder.
    let mut grind_groups: Vec<(Option<String>, Option<String>, Vec<Brew>)> = Vec::new();
    for s in stats.shots.iter().filter(|s| pull_service::grind_number(&s.grind).is_some()) {
        match grind_groups.iter_mut().find(|g| g.0 == s.grinder_id) {
            Some(g) => g.2.push(s.clone()),
            None => grind_groups.push((s.grinder_id.clone(), s.grinder_name.clone(), vec![s.clone()])),
        }
    }
    grind_groups.retain(|g| g.2.len() >= 2);
    let summary = stats.summary.clone();
    let days = stats.days.clone();
    let previous = stats.previous.clone();
    let flow = stats.flow.clone();
    let curves = flow.curves > 0 || previous.as_ref().is_some_and(|(_, _, pf)| pf.curves > 0);
    let msg = query_params::<Msg>(cx)?.clone();
    // "Left: 180 g" with "about 10 shots or 12 brews" under it; without a
    // bag size, "Made: 8 shots · 3 brews".
    let left = b.left();
    let left_row: Option<(&str, String, String)> = match left.grams_left_dg {
        Some(g) => {
            let counts = pull_domain::rules::bag_left_text(&pull_domain::rules::BagLeft { grams_left_dg: Some(g), ..left.clone() }, b.shots, b.brews);
            Some(("Left", format!("{} g", g / 10), counts.split_once(" · ").map(|(_, c)| c.to_owned()).unwrap_or_default()))
        }
        None => Some(crate::ui::bag_left(&b)).filter(|m| !m.is_empty()).map(|m| ("Made", m, String::new())),
    };
    let r = b.row.clone();
    let today = tz.day(pull_service::now());
    let roasted = r.roast_date.as_deref().and_then(|d| crate::dates::Dated::aged(d, today));
    // "Light" and where the bag is in its espresso window (its own, else
    // its degree's), if it has either.
    let level_label: Option<String> = r.roast_level.as_deref().and_then(pull_domain::roast::level_label).map(str::to_owned);
    // With a roast date: the full-width timeline; without: the window's days.
    let rest_bar: Option<crate::ui::RestBar> = crate::ui::rest_bar(&b, today);
    let rest_days: Option<(i64, i64)> = b.rest_window.filter(|_| rest_bar.is_none()).map(|w| (w.from, w.to));
    // When it went into the freezer and came out, each with its age; the
    // thaw row ends with how long it was frozen ("· 7 days frozen").
    let frozen: Option<crate::dates::Dated> = r.frozen_on.as_deref().and_then(|f| crate::dates::Dated::aged(f, today));
    let thawed: Option<crate::dates::Dated> = r.thawed_on.as_deref().and_then(|t| crate::dates::Dated::aged(t, today));
    let frozen_for = match b.frozen_days(today) {
        _ if b.frozen(today) => String::new(),
        0 => String::new(),
        1 => " · 1 day frozen".to_owned(),
        n => format!(" · {n} days frozen"),
    };
    // The quick freeze/thaw button: Thaw while it's in the freezer, Freeze
    // if it never was. A bag thawed already keeps its one freeze (the edit
    // page changes the days), and a finished one has neither.
    let freeze_action: Option<bool> = if r.archived_at.is_some() {
        None
    } else if b.frozen(today) {
        Some(false)
    } else if r.frozen_on.is_none() {
        Some(true)
    } else {
        None
    };
    let recent: Vec<Brew> = shots.iter().take(8).cloned().collect();
    // Filter brews of this bag, when there are any (Brew mode): the latest
    // in the list, the last 30 in the time chart, all in the dial-in.
    let all_brews: Vec<Brew> = if b.brews > 0 {
        p.brews(&pull_store::BrewQuery { mode: pull_store::BrewMode::Filter, bean_id: Some(id.clone()), limit: 500, ..Default::default() }).await?
    } else {
        Vec::new()
    };
    let filter_brews: Vec<Brew> = all_brews.iter().take(8).cloned().collect();
    let brew_times: Vec<Brew> = all_brews.iter().take(30).cloned().collect();
    // Dial-in: one chart per brewer, recipe and grinder (what a brew is
    // compared with), each with 2 brews or more with a numeric grind.
    let mut brew_groups: Vec<((Option<String>, Option<String>, Option<String>), String, Vec<Brew>)> = Vec::new();
    for s in all_brews.iter().filter(|s| pull_service::grind_number(&s.grind).is_some()) {
        let key = (s.brewer_id.clone(), s.recipe_id.clone(), s.grinder_id.clone());
        match brew_groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.2.push(s.clone()),
            None => {
                let name = [s.brewer_name.clone(), s.recipe_name.clone(), s.grinder_name.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                brew_groups.push((key, name, vec![s.clone()]));
            }
        }
    }
    brew_groups.retain(|g| g.2.len() >= 2);
    // Each charted brew's drawdown, from its curve, for the tips.
    let mut drawdowns: Vec<(String, i64)> = Vec::new();
    for s in brew_groups.iter().flat_map(|g| g.2.iter()) {
        if let Some(c) = p.curve(&s.id).await?
            && let Some(d) = pull_domain::brew::facts(&c.points(), s.duration_ds).drawdown_ds
        {
            drawdowns.push((s.id.clone(), d));
        }
    }
    // A new bag: roasted today unless picked otherwise.
    let (ty, tm, td) = pull_domain::rules::civil_from_days(today);
    let today_iso = format!("{ty:04}-{tm:02}-{td:02}");
    let rebuy_title = format!("New bag of {}", r.name);
    // Just added from another bag (see `rebuy`): offer to take it back.
    let added_from = query_params::<AddedQuery>(cx)?.added.clone().filter(|_| b.shots + b.brews == 0);
    let flavours = pull_domain::flavour::notes(&r.aromatics);
    let origin_line = r.origin_line();
    let details: Vec<(&'static str, String)> = r.details().into_iter().map(|(l, v)| (l, v.to_owned())).collect();
    let roast_type = r.roasting_type.as_deref().and_then(pull_domain::bean::roasting_type_label);
    // The figures: espresso (the bag's dose and target, the last shot's
    // grind) when it's pulled or meant for it; filter (the last brew) when
    // it's brewed.
    let show_espresso = b.shots > 0 || matches!(r.roasting_type.as_deref(), None | Some("espresso") | Some("omni"));
    let last_brew = b.last_brew();
    let filter_head: String = last_brew
        .as_ref()
        .map(|l| [l.brewer.clone().unwrap_or_default(), crate::dates::Dated::on(&tz, l.at).text].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", "))
        .unwrap_or_default();
    let status_tag = if r.archived_at.is_some() { "Finished" } else if b.shots + b.brews == 0 { "New bag" } else { "" };
    let hero_tag = [status_tag, if r.decaffeinated { "Decaf" } else { "" }].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
    Ok(view! {
        <main id="main">
            <a class="back" href="/">icon(name: "back") "Beans"</a>
            <div class="page-head">
                <h1>(&r.name)</h1>
                <div class="head-actions">
                    <a class="pill keep-label" href=(edit_path(&id))>icon(name: "edit") <span class="lbl">"Edit"</span></a>
                    // Stays in the row on the phone too, as an icon.
                    if let Some(into) = freeze_action {
                        <form class="inline" method="post" action=(format!("/beans/{id}/freeze"))>
                            if into {
                                <input type="hidden" name="frozen" value="1">
                                <button class="pill" type="submit" title="Into the freezer today: the resting window pauses and it stays off the hub" aria-label="Freeze">icon(name: "freeze") <span class="lbl">"Freeze"</span></button>
                            } else {
                                <input type="hidden" name="frozen" value="0">
                                <button class="pill" type="submit" title="Out of the freezer today: the resting window carries on" aria-label="Thaw">icon(name: "thaw") <span class="lbl">"Thaw"</span></button>
                            }
                        </form>
                    }
                    <div class="head-extra">
                    <details class="rebuy-pop">
                        <summary class="pill" title="A new bag of this coffee">icon(name: "rebuy") <span class="lbl">"New bag"</span></summary>
                        <div class="menu-pop rebuy-card">
                            <p class="rebuy-title">(&rebuy_title)</p>
                            rebuy_form(id: id.clone(), today: today_iso.clone(), today_day: today, window: b.rest_window)
                        </div>
                    </details>
                    <form class="inline" method="post" action=(format!("/beans/{id}/archive"))>
                        if r.archived_at.is_none() {
                            <input type="hidden" name="archived" value="1">
                            <button class="pill" type="submit" title="Finished: hide it from the list and the hub">icon(name: "archive") <span class="lbl">"Finish"</span></button>
                        } else {
                            <input type="hidden" name="archived" value="0">
                            <button class="pill" type="submit">icon(name: "unarchive") <span class="lbl">"Use again"</span></button>
                        }
                    </form>
                    </div>
                    <details class="head-more">
                        <summary class="pill" aria-label="More">icon(name: "more")</summary>
                        <div class="menu-pop">
                    // Without JS: a new bag roasted today; with it, the roast
                    // date sheet (pull.js).
                    <form class="inline" method="post" action=(format!("/beans/{id}/rebuy"))>
                        <input type="hidden" name="roast_date" value=(&today_iso)>
                        <button class="menu-item" type="submit" data-rebuy-open=(&rebuy_title)>icon(name: "rebuy") <span class="lbl">"New bag"</span></button>
                    </form>
                    <form class="inline" method="post" action=(format!("/beans/{id}/archive"))>
                        if r.archived_at.is_none() {
                            <input type="hidden" name="archived" value="1">
                            <button class="menu-item" type="submit" title="Finished: hide it from the list and the hub">icon(name: "archive") <span class="lbl">"Finish"</span></button>
                        } else {
                            <input type="hidden" name="archived" value="0">
                            <button class="menu-item" type="submit">icon(name: "unarchive") <span class="lbl">"Use again"</span></button>
                        }
                    </form>
                        </div>
                    </details>
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            if let Some(from) = &added_from {
                <div class="toast undo-toast" role="status" data-undo="">
                    <span>"New bag added"</span>
                    <form method="post" action=(format!("/beans/{id}/discard"))>
                        <input type="hidden" name="from" value=(from)>
                        <button class="undo-btn" type="submit">icon(name: "undo") "Undo"</button>
                    </form>
                </div>
            }
            <div class="bean-view two-col">
              <div class="col-a">
                <div class="card hero">
                    <div class="hero-img" style=(format!("view-transition-name: bag-{id}"))>
                        if let Some(c) = &cutout {
                            <img src=(file_url(&c.id, &c.sha256, "large")) alt=(format!("{} bag", r.name))>
                        } else if let Some(ph) = photos.first() {
                            <img class="photo" src=(file_url(&ph.id, &ph.sha256, "large")) alt=(format!("{} bag", r.name))>
                        } else {
                            crate::ui::drop_icon(class: "drop faint")
                        }
                    </div>
                    <div class="hero-body">
                        if !hero_tag.is_empty() { <span class="tag">(&hero_tag)</span> }
                        <div class="secondary">
                            (b.roaster_name.clone().unwrap_or_default())
                            if b.roaster_name.is_some() && !origin_line.is_empty() { " · " }
                            (&origin_line)
                        </div>
                        if !flavours.is_empty() {
                            <ul class="flavours" aria-label="Flavour profile">
                                for f in &flavours { <li>(f)</li> }
                            </ul>
                        }
                        if show_espresso {
                            <div class="fig-group">
                                <div class="fig-head"><b>"Espresso"</b></div>
                                <div class="figures">
                                    <div><span class="label">"Dose"</span><span class="num-unit mid"><span class="n">(r.dose_dg.map(tenths).unwrap_or_else(|| "–".into()))</span><span class="unit">"g"</span></span></div>
                                    <div><span class="label">"Target"</span><span class="num-unit mid"><span class="n">(r.target_g)</span><span class="unit">"g"</span></span></div>
                                    <div><span class="label">"Grind"</span><span class="num-unit mid"><span class="n">(b.last_grind.clone().unwrap_or_else(|| "–".into()))</span></span></div>
                                </div>
                            </div>
                        }
                        if let Some(l) = &last_brew {
                            <div class="fig-group">
                                <div class="fig-head"><b>"Filter"</b> if !filter_head.is_empty() { <span>"· " (&filter_head)</span> }</div>
                                <div class="figures">
                                    <div><span class="label">"Dose"</span><span class="num-unit mid"><span class="n">(l.dose_dg.map(tenths).unwrap_or_else(|| "–".into()))</span><span class="unit">"g"</span></span></div>
                                    <div><span class="label">"Water"</span><span class="num-unit mid"><span class="n">(l.water_dg.map(crate::app::brews::brew_id::grams).unwrap_or_else(|| "–".into()))</span><span class="unit">"g"</span></span></div>
                                    <div><span class="label">"Grind"</span><span class="num-unit mid"><span class="n">(if l.grind.trim().is_empty() { "–".to_owned() } else { l.grind.trim().to_owned() })</span></span></div>
                                </div>
                            </div>
                        }
                        <div class="rows">
                            if let Some(rd) = &roasted { <div class="r"><span class="l">"Roasted"</span><span>crate::dates::when(d: rd.clone())</span></div> } else { <div class="r"><span class="l">"Roasted"</span><span class="secondary">"Unknown"</span></div> }
                            if let Some(l) = &level_label { <div class="r"><span class="l">"Roast"</span><span>(l)</span></div> }
                            if let Some(rb) = &rest_bar {
                                <div class="rest-block" role="img" aria-label=(rb.aria())>
                                    <div class="rest-top"><span class=(rb.dot)></span>(&rb.label)</div>
                                    <div class="rest-bar">
                                        <span class=(if rb.in_window { "win strong" } else { "win" }) style=(format!("left:{:.2}%;width:{:.2}%", rb.window_left, rb.window_width))></span>
                                        <span class=(if rb.frozen { "today frozen" } else { "today" }) data-state=(rb.dot.trim_start_matches("dot ")) style=(format!("left:{0:.2}%;transform:translate(-{0:.2}%, -50%)", rb.today))></span>
                                    </div>
                                    <div class="rest-caption"><span>"Day " (rb.age) " off roast"</span><span>"Window " (rb.from) "–" (rb.to) " days"</span></div>
                                </div>
                            } else if let Some((f, t)) = rest_days {
                                <div class="r"><span class="l">"Rest window"</span><span>(f) "–" (t) " days"</span></div>
                            }
                            if let Some(t) = &roast_type { <div class="r"><span class="l">"Roast type"</span><span>(t)</span></div> }
                            if let Some(fz) = &frozen {
                                <div class="r"><span class="l">"Frozen"</span><span>crate::dates::when(d: fz.clone())</span></div>
                                <div class="r"><span class="l">"Thawed"</span>if let Some(th) = &thawed { <span>crate::dates::when(d: th.clone()) (&frozen_for)</span> } else { <span>"Still frozen"</span> }</div>
                            }
                            if let Some(bag) = r.bag_g { <div class="r"><span class="l">"Bag"</span><span>(bag) " g"</span></div> }
                            if let Some(p) = r.price_ct { <div class="r"><span class="l">"Price"</span><span>"€" (pull_domain::bean::cents(p))</span></div> }
                            <div class="r r-rate"><span class="l">"Rating"</span>quick_rating(action: format!("/beans/{id}/rating"), rating: r.rating.unwrap_or(0))</div>
                            if let Some((label, main, more)) = &left_row {
                                <div class="r r-left"><span class="l">(*label)</span><span class="v">(main) if !more.is_empty() { <span class="secondary">(more)</span> }</span></div>
                            }
                            if let Some(u) = &r.url { <div class="r"><span class="l">"Shop"</span><a href=(u) rel="noopener" target="_blank">(u.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/'))</a></div> }
                        </div>
                        if !r.note.is_empty() { <p class="note">(&r.note)</p> }
                    </div>
                </div>
                if !details.is_empty() || r.cup_score_d.is_some() {
                    <section class="card">
                        <div class="section-head"><h2>"Origin"</h2></div>
                        <div class="rows">
                            for (l, v) in &details { <div class="r"><span class="l">(l)</span><span>(v)</span></div> }
                            if let Some(c) = r.cup_score_d { <div class="r"><span class="l">"Cup score"</span><span>(pull_domain::bean::score(c)) " points"</span></div> }
                        </div>
                    </section>
                }
                if !photos.is_empty() {
                    <section class="card bean-photos">
                        <div class="section-head"><h2>"Photos"</h2><a class="quiet" href=(edit_path(&id))>"Manage" icon(name: "next")</a></div>
                        <div class="gallery">
                            for ph in &photos {
                                <a href=(file_url(&ph.id, &ph.sha256, "large")) target="_blank" rel="noopener" data-lightbox=""><img src=(file_url(&ph.id, &ph.sha256, "thumb")) alt="" loading="lazy"></a>
                            }
                        </div>
                    </section>
                }
              </div>
              <div class="col-b">
                if show_espresso || b.brews == 0 {
                <section class="card">
                    <div class="section-head"><h2>"Espresso"</h2><a class="quiet" href=(format!("/brews?mode=espresso&bean={id}"))>"All " (b.shots) icon(name: "next")</a></div>
                    if shots.len() >= 2 {
                        time_chart(shots: shots.clone(), tz: tz.clone(), filter: false)
                    }
                    if recent.is_empty() {
                        <p class="secondary">"No shots with this bag yet."</p>
                    } else {
                        // One table: headed columns on wide screens; on the phone
                        // each row reads "35.7 s" over "Today 20:39 · 35.5 g ·
                        // 1:2.0 · grind 17.5", the units naming the numbers.
                        <table class="shot-table">
                            <thead><tr>
                                <th scope="col">"When"</th><th scope="col">"Time"</th><th scope="col">"Yield"</th>
                                <th scope="col">"Ratio"</th><th scope="col">"Grind"</th><th scope="col">"Rating"</th>
                            </tr></thead>
                            <tbody>
                                for s in &recent {
                                    <tr>
                                        <td class="c-when">crate::dates::when(d: crate::dates::Dated::at(&tz, s.when()))</td>
                                        <td class="c-time"><a href=(format!("/brews/{}", s.id))>(tenths(s.duration_ds)) " s"</a></td>
                                        <td class=(if s.yield_dg.is_some() { "c-yield" } else { "c-yield empty" })>if let Some(y) = s.yield_dg { (tenths(y)) " g" } else { "–" }</td>
                                        <td class=(if s.yield_dg.is_some() && s.dose_dg.is_some() { "c-ratio" } else { "c-ratio empty" })>(crate::ui::ratio(s.yield_dg, s.dose_dg).unwrap_or_else(|| "–".into()))</td>
                                        <td class=(if s.grind.is_empty() { "c-grind is-empty" } else { "c-grind" })>if s.grind.is_empty() { "–" } else { <span class="pre">"grind "</span> (&s.grind) }</td>
                                        <td class="c-rating">drops(rating: s.rating)</td>
                                    </tr>
                                }
                            </tbody>
                        </table>
                    }
                    if summary.shots >= 2 {
                        <div class="card-sub"><h3>"Dial-in"</h3></div>
                        for (_, name, shots) in &grind_groups {
                            grind_chart(shots: shots.clone(), tz: tz.clone(), grinder: name.clone(), filter: false, drawdowns: Vec::new())
                        }
                    if days.len() >= 2 {
                        <div class="table-scroll"><table class="stat-table">
                            <caption>"By days off roast"</caption>
                            <thead><tr><th scope="col">"Day"</th><th scope="col">"Shots"</th><th scope="col">"Time"</th> if curves { <th scope="col">"First drops"</th><th scope="col">"Drops to stop"</th> } <th scope="col">"Ratio"</th><th scope="col">"Rating"</th></tr></thead>
                            <tbody>
                                for d in &days {
                                    <tr>
                                        <th scope="row">(d.days_off_roast)</th>
                                        <td>(d.summary.shots)</td>
                                        <td>(fmt_time(d.summary.time_s))</td>
                                        if curves {
                                            <td>(fmt_time(d.flow.first_drops_s))</td>
                                            <td>(fmt_time(d.flow.drops_to_stop_s))</td>
                                        }
                                        <td>(fmt_ratio(d.summary.ratio))</td>
                                        <td>(fmt_rating(&d.summary))</td>
                                    </tr>
                                }
                            </tbody>
                        </table></div>
                    }
                    <table class="stat-table compare">
                        <caption>if previous.is_some() { "This bag and the last one" } else { "This bag" }</caption>
                        <thead><tr><th scope="col"></th><th scope="col">"This bag"</th>
                            if let Some((pb, _, _)) = &previous {
                                <th scope="col"><a href=(format!("/beans/{}", pb.row.id))>if let Some(d) = pb.row.roast_date.as_deref().and_then(|d| crate::dates::Dated::aged(d, today)) { "Last bag, roasted " crate::dates::when(d: d) } else { "Last bag" }</a></th>
                            }
                        </tr></thead>
                        <tbody>
                            <tr><th scope="row">"Shots"</th><td>(summary.shots)</td> if let Some((_, ps, _)) = &previous { <td>(ps.shots)</td> }</tr>
                            <tr><th scope="row">"Mean time"</th><td>(fmt_time(summary.time_s))</td> if let Some((_, ps, _)) = &previous { <td>(fmt_time(ps.time_s))</td> }</tr>
                            if curves {
                                <tr><th scope="row">"First drops"</th><td>(fmt_time(flow.first_drops_s))</td> if let Some((_, _, pf)) = &previous { <td>(fmt_time(pf.first_drops_s))</td> }</tr>
                                <tr><th scope="row">"Drops to stop"</th><td>(fmt_time(flow.drops_to_stop_s))</td> if let Some((_, _, pf)) = &previous { <td>(fmt_time(pf.drops_to_stop_s))</td> }</tr>
                            }
                            <tr><th scope="row">"Mean ratio"</th><td>(fmt_ratio(summary.ratio))</td> if let Some((_, ps, _)) = &previous { <td>(fmt_ratio(ps.ratio))</td> }</tr>
                            <tr><th scope="row">"Mean rating"</th><td>(fmt_rating(&summary))</td> if let Some((_, ps, _)) = &previous { <td>(fmt_rating(ps))</td> }</tr>
                            <tr><th scope="row">"Grind"</th><td>(fmt_grind(&summary))</td> if let Some((_, ps, _)) = &previous { <td>(fmt_grind(ps))</td> }</tr>
                        </tbody>
                    </table>

                    }
                </section>
                }

                if !filter_brews.is_empty() {
                    <section class="card">
                        <div class="section-head"><h2>"Filter"</h2><a class="quiet" href=(format!("/brews?mode=filter&bean={id}"))>"All " (b.brews) icon(name: "next")</a></div>
                        if brew_times.len() >= 2 {
                            time_chart(shots: brew_times.clone(), tz: tz.clone(), filter: true)
                        }
                        <table class="shot-table">
                            <thead><tr>
                                <th scope="col">"When"</th><th scope="col">"Time"</th><th scope="col">"Water"</th>
                                <th scope="col">"Ratio"</th><th scope="col">"Grind"</th><th scope="col">"Rating"</th>
                            </tr></thead>
                            <tbody>
                                for s in &filter_brews {
                                    <tr>
                                        <td class="c-when">crate::dates::when(d: crate::dates::Dated::at(&tz, s.when()))</td>
                                        <td class="c-time"><a href=(format!("/brews/{}", s.id))>(pull_domain::brew::clock(s.duration_ds))</a></td>
                                        <td class=(if s.water_dg.is_some() { "c-yield" } else { "c-yield empty" })>if let Some(w) = s.water_dg { (crate::app::brews::brew_id::grams(w)) " g" } else { "–" }</td>
                                        <td class="c-ratio">(pull_domain::brew::water_ratio(s.water_dg, s.dose_dg).map(|r| format!("1:{r:.1}")).unwrap_or_else(|| "–".into()))</td>
                                        <td class=(if s.grind.is_empty() { "c-grind is-empty" } else { "c-grind" })>if s.grind.is_empty() { "–" } else { <span class="pre">"grind "</span> (&s.grind) }</td>
                                        <td class="c-rating">drops(rating: s.rating)</td>
                                    </tr>
                                }
                            </tbody>
                        </table>
                        if !brew_groups.is_empty() {
                            <div class="card-sub"><h3>"Dial-in"</h3></div>
                            for (_, name, brews) in &brew_groups {
                                grind_chart(shots: brews.clone(), tz: tz.clone(), grinder: Some(name.clone()).filter(|n| !n.is_empty()), filter: true, drawdowns: drawdowns.clone())
                            }
                        }
                    </section>
                }

              </div>
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct ArchiveForm {
    archived: String,
}

#[derive(Deserialize)]
pub struct FreezeForm {
    frozen: String,
}

/// Freeze: into the freezer today. Thaw: out of it today, keeping the day
/// it went in.
#[route(POST "./freeze")]
pub async fn freeze(cx: &Cx, Form(f): Form<FreezeForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    let p = pull(cx);
    let b = p.bean(&id).await?;
    let today = p.local_tz().await.day(pull_service::now());
    let (y, m, d) = pull_domain::rules::civil_from_days(today);
    let day = format!("{y:04}-{m:02}-{d:02}");
    let (days, done) = if f.frozen == "1" {
        if b.row.frozen_on.is_some() {
            return Ok(back(&view_path(&id), "error", "This bag has a freeze already: change its days on the edit page"));
        }
        ((day, None), "Frozen")
    } else {
        match b.row.frozen_on.clone() {
            Some(from) if b.frozen(today) => ((from, Some(day)), "Thawed"),
            _ => return Ok(back(&view_path(&id), "error", "This bag isn't in the freezer")),
        }
    };
    let input = pull_store::BeanInput { freeze: Some(Some(days)), ..Default::default() };
    match p.update_bean(&id, &input, None).await {
        Ok(_) => Ok(back(&view_path(&id), "saved", done)),
        Err(e) => Ok(back(&view_path(&id), "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct RatingForm {
    #[serde(default)]
    rating: String,
}

/// The quick rating on the bag page: 1–5, 0 clears.
#[route(POST "./rating")]
pub async fn rate(cx: &Cx, Form(f): Form<RatingForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    let Ok(r) = f.rating.trim().parse::<i64>() else {
        return Ok(back(&view_path(&id), "error", "Pick a rating from 1 to 5"));
    };
    let rating = (r > 0).then_some(r);
    let input = pull_store::BeanInput { rating: Some(rating), ..Default::default() };
    match pull(cx).update_bean(&id, &input, None).await {
        Ok(_) => Ok(back(&view_path(&id), "saved", if rating.is_some() { "Rated" } else { "Rating cleared" })),
        Err(e) => Ok(back(&view_path(&id), "error", &user_error(e)?)),
    }
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<ArchiveForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let on = f.archived == "1";
    let id = bean_id(cx)?.clone();
    pull(cx).archive_bean(&id, on, None).await?;
    Ok(back(&view_path(&id), "saved", if on { "Finished" } else { "In use again" }))
}

#[query_params(error = bad_request)]
#[derive(Clone, Default)]
pub struct AddedQuery {
    /// The bag a just-added one was copied from.
    added: Option<String>,
}

#[derive(Deserialize)]
pub struct RebuyForm {
    /// "YYYY-MM-DD"; empty: not known yet.
    #[serde(default)]
    roast_date: String,
}

/// A new bag of the same coffee (photos and cutout too), on its own page
/// with "New bag added · Undo".
#[route(POST "./rebuy")]
pub async fn rebuy(cx: &Cx, Form(f): Form<RebuyForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let from = bean_id(cx)?.clone();
    let date = Some(f.roast_date.trim().to_owned()).filter(|d| !d.is_empty());
    match pull(cx).rebuy_bean(&from, date, None).await {
        Ok(b) => Ok(see_other(format!("{}?added={from}", view_path(&b.row.id)))),
        Err(e) => Ok(back(&view_path(&from), "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct DiscardForm {
    #[serde(default)]
    from: String,
}

/// The toast's Undo: the bag just added goes (it has no shots yet), back to
/// the one it came from.
#[route(POST "./discard")]
pub async fn discard(cx: &Cx, Form(f): Form<DiscardForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    let p = pull(cx);
    match p.delete_bean(&id, None).await {
        Ok(_) => {
            let to = if !f.from.is_empty() && p.bean(&f.from).await.is_ok() { view_path(&f.from) } else { "/".into() };
            Ok(back(&to, "saved", "New bag removed"))
        }
        Err(e) => Ok(back(&view_path(&id), "error", &user_error(e)?)),
    }
}

/// The roast date for a new bag: a date picker set to today, quick days
/// that set it (shown by pull.js), and what the date means for resting.
#[topcoat::view::component]
async fn rebuy_form(cx: &Cx, id: String, today: String, today_day: i64, window: Option<pull_domain::roast::RestWindow>) -> Result<impl View> {
    let (from, to) = window.map(|w| (w.from, w.to)).unzip();
    Ok(view! {
        <form class="rebuy-form" method="post" action=(format!("/beans/{id}/rebuy")) data-today=(&today) data-rest-from=(from) data-rest-to=(to)>
            <div class="field">
                <label for=(format!("rebuy-date-{id}"))>"Roasted"</label>
                <input id=(format!("rebuy-date-{id}")) type="date" name="roast_date" value=(&today)>
            </div>
            <div class="quick-days" role="group" aria-label="Quick dates" hidden="">
                <button type="button" data-days="0" aria-pressed="true">"Today"</button>
                <button type="button" data-days="1" aria-pressed="false">"Yesterday"</button>
                <button type="button" data-days="2" aria-pressed="false">"2 days ago"</button>
                <button type="button" data-days="" aria-pressed="false">"Not known yet"</button>
            </div>
            if window.is_some() {
                <p class="help rebuy-rest" aria-live="polite">(rest_preview(window, Some(today_day), today_day))</p>
            }
            <p class="help">"Copies the name, roaster, recipe, photos and hub image."</p>
            <button class="pill main" type="submit">icon(name: "check") "Add bag"</button>
        </form>
    })
}

/// What a roast day means for a bag with this window, seen from today:
/// "Resting, ready from 16 Dec · best until 23 Dec". pull.js says the same
/// as the date changes.
fn rest_preview(window: Option<pull_domain::roast::RestWindow>, roast: Option<i64>, today: i64) -> String {
    let Some(w) = window else { return String::new() };
    let Some(r) = roast else { return "No roast date yet: the resting count starts once you add it.".into() };
    let (ready, until) = (r + w.from, r + w.to);
    let day = |d: i64| crate::dates::plain_day(d, today);
    if today < ready {
        format!("Resting, ready from {} · best until {}", day(ready), day(until))
    } else if today <= until {
        format!("In its window, best until {}", day(until))
    } else {
        format!("Past its best since {}", day(until + 1))
    }
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    match pull(cx).delete_bean(&id, None).await {
        Ok(t) => Ok(crate::ui::undoable("/", &t)),
        Err(e) => Ok(back(&edit_path(&id), "error", &user_error(e)?)),
    }
}

#[derive(Deserialize)]
pub struct ImageForm {
    image_id: String,
    action: String,
}

#[route(POST "./image")]
pub async fn image(cx: &Cx, Form(f): Form<ImageForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let id = bean_id(cx)?.clone();
    let img = p.image(&f.image_id).await?;
    if img.bean_id != id {
        return Err(topcoat::router::error::not_found().into());
    }
    match f.action.as_str() {
        "cover" => p.make_cover(&f.image_id).await?,
        "delete" => p.delete_image(&f.image_id).await?,
        _ => {}
    }
    Ok(see_other(edit_path(&id)))
}

async fn upload(cx: &Cx, mut mp: Multipart, cutout: bool) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    let here = edit_path(&id);
    let mut n = 0;
    let mut errors = Vec::new();
    let mut small = false;
    while let Some(field) = mp.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or("file").to_owned();
        let data = field.bytes().await?;
        if data.is_empty() {
            continue;
        }
        match pull(cx).add_image_noted(&id, data.to_vec(), cutout).await {
            Ok((_, s)) => {
                n += 1;
                small |= s;
            }
            Err(e) => errors.push(format!("{name}: {}", user_error(e)?)),
        }
        if cutout {
            break;
        }
    }
    if !errors.is_empty() {
        return Ok(back(&here, "error", &errors.join(" ")));
    }
    Ok(match (cutout, n) {
        (_, 0) => see_other(here),
        (true, _) if small => back(&here, "saved", "Cutout saved. The bag in it is small, so it may look soft: a bigger image would be sharper."),
        (true, _) => back(&here, "saved", "Cutout saved"),
        (false, 1) => back(&here, "saved", "Photo added"),
        (false, n) => back(&here, "saved", &format!("{n} photos added")),
    })
}

#[route(POST "./photos")]
pub async fn photos_upload(cx: &Cx, mp: Multipart) -> Result<SeeOther> {
    upload(cx, mp, false).await
}

#[route(POST "./cutout")]
pub async fn cutout_upload(cx: &Cx, mp: Multipart) -> Result<SeeOther> {
    upload(cx, mp, true).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_line_reads_the_roast_day_from_today() {
        let w = Some(pull_domain::roast::RestWindow { from: 7, to: 14, own: false });
        let today = pull_domain::rules::days_from_civil(2026, 12, 9);
        assert_eq!(rest_preview(w, Some(today), today), "Resting, ready from 16 Dec · best until 23 Dec");
        assert_eq!(rest_preview(w, Some(today - 10), today), "In its window, best until 13 Dec");
        assert_eq!(rest_preview(w, Some(today - 20), today), "Past its best since 4 Dec");
        assert_eq!(rest_preview(w, None, today), "No roast date yet: the resting count starts once you add it.");
        assert_eq!(rest_preview(None, Some(today), today), "");
    }
}
