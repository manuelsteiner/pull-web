//! One bag: what it is, how its shots went, how it looks on the hub.
//! Editing is on `./edit`; the actions here are small and reversible.

pub mod edit;

use pull_store::{Brew, ShotQuery};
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
    ui::{back, bag_meta, drops, file_url, guard, hm, icon, notices, pull, tenths, user_error},
};

module_param!(pub bean_id: String else bad_request);

pub fn view_path(id: &str) -> String {
    format!("/beans/{id}")
}

pub fn edit_path(id: &str) -> String {
    format!("/beans/{id}/edit")
}

/// The hub's ready screen at half size, dark and light, with the bag morph.
#[topcoat::view::component]
pub async fn hub_preview(cx: &Cx, name: String, origin: String, target_g: i64, tag: &'static str, cutout: Option<pull_store::Image>) -> Result<impl View> {
    Ok(view! {
        <div class="hub-previews">
            for theme in ["dark", "light"] {
                <figure class="hub-preview">
                    <div class=(if theme == "light" { "hub-screen light" } else { "hub-screen" })>
                        <div class="col">
                            <div class="htag">(tag)</div>
                            <div class="hname" data-preview-out="name">(&name)</div>
                            <div class="horigin" data-preview-out="origin">(&origin)</div>
                            <div class=(if cutout.is_some() { "slot has-bag" } else { "slot" })>
                                if let Some(c) = &cutout {
                                    <img src=(file_url(&c.id, &c.sha256, "hub")) alt="" width=(c.width.min(132) / 2)>
                                }
                                <span class="grams"><span class="n" data-preview-out="target">(target_g)</span><span class="unit">"g"</span></span>
                            </div>
                        </div>
                        <div class="hhint">"Move paddle or hold to start"</div>
                    </div>
                    <figcaption class="tag">(if theme == "light" { "Light" } else { "Dark" })</figcaption>
                </figure>
            }
        </div>
        if cutout.is_some() {
            <button class="pill small" type="button" data-play="">"Play"</button>
        }
    })
}

/// Shot time over the bag's shots (oldest left). One series: no legend; the
/// list under it is the table view.
#[topcoat::view::component]
async fn time_chart(cx: &Cx, shots: Vec<Brew>, tz: pull_domain::tz::Tz) -> Result<impl View> {
    // Grid and line in an SVG stretched to the plot (strokes don't scale);
    // dots and labels are HTML placed in percent, so text keeps its size.
    let pts: Vec<Brew> = shots.into_iter().rev().collect();
    let secs: Vec<f64> = pts.iter().map(|s| s.duration_ds as f64 / 10.0).collect();
    let lo = (secs.iter().cloned().fold(f64::MAX, f64::min) - 2.0).floor().max(0.0);
    let hi = (secs.iter().cloned().fold(f64::MIN, f64::max) + 2.0).ceil();
    let (lo, hi) = if hi - lo < 6.0 { ((lo - 2.0).max(0.0), hi + 2.0) } else { (lo, hi) };
    let n = pts.len().max(1);
    let x = move |i: usize| if n == 1 { 50.0 } else { 2.0 + 96.0 * i as f64 / (n - 1) as f64 };
    let y = move |v: f64| 100.0 * (1.0 - (v - lo) / (hi - lo));
    let step = ((hi - lo) / 3.0).ceil().max(1.0);
    let mut ticks: Vec<(f64, String)> = Vec::new();
    let mut v = (lo / step).ceil() * step;
    while v <= hi {
        ticks.push((y(v), format!("{v:.0}")));
        v += step;
    }
    let line: String = secs.iter().enumerate().map(|(i, s)| format!("{}{:.2},{:.2}", if i == 0 { "M" } else { "L" }, x(i), y(*s))).collect();
    let today = tz.day(pull_service::now());
    let first = pts.first().map(|s| crate::ui::day_label(tz.day(s.when()), today)).unwrap_or_default();
    let last = pts.last().map(|s| crate::ui::day_label(tz.day(s.when()), today)).unwrap_or_default();
    let dots: Vec<(String, String)> = pts
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let label = format!(
                "{}, {}: {} s{}",
                crate::ui::day_label(tz.day(s.when()), today),
                hm(&tz, s.when()),
                tenths(s.duration_ds),
                s.yield_dg.map(|y| format!(", {} g", tenths(y))).unwrap_or_default()
            );
            (format!("left:{:.2}%;top:{:.2}%", x(i), y(s.duration_ds as f64 / 10.0)), label)
        })
        .collect();
    let aria = format!("Time per shot, {} shots, from {} to {}", pts.len(), first, last);
    Ok(view! {
        <figure class="chart" role="img" aria-label=(aria)>
            <figcaption><span class="chart-title">"Time per shot"</span>" " <span class="dim">"in seconds"</span></figcaption>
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
    let shots = p.shots(&ShotQuery { bean_id: Some(id.clone()), before: None, limit: 30 }).await?;
    let msg = query_params::<Msg>(cx)?.clone();
    let meta = bag_meta(&tz, &b);
    let r = b.row.clone();
    let today = tz.day(pull_service::now());
    let roasted = r.roast_date.clone().map(|d| match crate::ui::days_off_roast(&tz, &Some(d.clone())) {
        Some(n) if n >= 0 => format!("{d} · {n} days ago"),
        _ => d,
    });
    let recent: Vec<Brew> = shots.iter().take(8).cloned().collect();
    let tag = if b.shots == 0 { "New bag" } else { "" };
    Ok(view! {
        <main id="main">
            <a class="back" href="/">icon(name: "back") "Beans"</a>
            <div class="page-head">
                <h1>(&r.name)</h1>
                <div class="head-actions">
                    <a class="pill" href=(edit_path(&id))>icon(name: "edit") <span class="lbl">"Edit"</span></a>
                    <form class="inline" method="post" action=(format!("/beans/{id}/rebuy"))>
                        <button class="pill" type="submit" title="A new bag of this coffee, roasted today">icon(name: "rebuy") <span class="lbl">"New bag"</span></button>
                    </form>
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
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class="bean-view">
                <div class="card hero">
                    <div class="hero-img">
                        if let Some(c) = &cutout {
                            <img src=(file_url(&c.id, &c.sha256, "large")) alt=(format!("{} bag", r.name))>
                        } else if let Some(ph) = photos.first() {
                            <img class="photo" src=(file_url(&ph.id, &ph.sha256, "large")) alt=(format!("{} bag", r.name))>
                        } else {
                            crate::ui::drop_icon(class: "drop faint")
                        }
                    </div>
                    <div class="hero-body">
                        if r.archived_at.is_some() { <span class="tag">"Finished"</span> } else if b.shots == 0 { <span class="tag">"New bag"</span> }
                        <div class="secondary">
                            (b.roaster_name.clone().unwrap_or_default())
                            if b.roaster_name.is_some() && !r.origin.is_empty() { " · " }
                            (&r.origin)
                        </div>
                        <div class="figures">
                            <div><span class="label">"Target"</span><span class="num-unit mid"><span class="n">(r.target_g)</span><span class="unit">"g"</span></span></div>
                            <div><span class="label">"Dose"</span><span class="num-unit mid"><span class="n">(r.dose_dg.map(tenths).unwrap_or_else(|| "–".into()))</span><span class="unit">"g"</span></span></div>
                            <div><span class="label">"Grind"</span><span class="num-unit mid"><span class="n">(b.last_grind.clone().unwrap_or_else(|| "–".into()))</span></span></div>
                        </div>
                        <div class="rows">
                            if let Some(rd) = &roasted { <div class="r"><span class="l">"Roasted"</span><span>(rd)</span></div> }
                            if let Some(bag) = r.bag_g { <div class="r"><span class="l">"Bag"</span><span>(bag) " g"</span></div> }
                            if !meta.is_empty() { <div class="r"><span class="l">"Status"</span><span>(&meta)</span></div> }
                            if let Some(u) = &r.url { <div class="r"><span class="l">"Shop"</span><a href=(u) rel="noopener" target="_blank">(u.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/'))</a></div> }
                        </div>
                        if !r.note.is_empty() { <p class="note">(&r.note)</p> }
                    </div>
                </div>

                <section class="card">
                    <div class="section-head"><h2>"Shots"</h2><a class="quiet" href=(format!("/shots?bean={id}"))>"All " (b.shots) icon(name: "next")</a></div>
                    if shots.len() >= 2 {
                        time_chart(shots: shots.clone(), tz: tz.clone())
                    }
                    if recent.is_empty() {
                        <p class="secondary">"No shots with this bag yet."</p>
                    } else {
                        <ul class="list">
                            for s in &recent {
                                <li>
                                    <a href=(format!("/shots/{}", s.id))>
                                        <span class="when muted">(crate::ui::day_label(tz.day(s.when()), today)) ", " (hm(&tz, s.when()))</span>
                                        <span class="what"><span><span class="num">(tenths(s.duration_ds)) " s"</span>
                                            if let Some(y) = s.yield_dg { <span class="muted">" · " (tenths(y)) " g"</span> }
                                            if !s.grind.is_empty() { <span class="muted">" · grind " (&s.grind)</span> }
                                        </span></span>
                                        drops(rating: s.rating)
                                    </a>
                                </li>
                            }
                        </ul>
                    }
                </section>

                <section class="card">
                    <div class="section-head"><h2>"On the hub"</h2></div>
                    hub_preview(name: r.name.clone(), origin: r.origin.clone(), target_g: r.target_g, tag: tag, cutout: cutout.clone())
                </section>

                if !photos.is_empty() {
                    <section class="card">
                        <div class="section-head"><h2>"Photos"</h2><a class="quiet" href=(edit_path(&id))>"Manage" icon(name: "next")</a></div>
                        <div class="gallery">
                            for ph in &photos {
                                <a href=(file_url(&ph.id, &ph.sha256, "large")) target="_blank" rel="noopener"><img src=(file_url(&ph.id, &ph.sha256, "thumb")) alt="" loading="lazy"></a>
                            }
                        </div>
                    </section>
                }
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct ArchiveForm {
    archived: String,
}

#[route(POST "./archive")]
pub async fn archive(cx: &Cx, Form(f): Form<ArchiveForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let on = f.archived == "1";
    let id = bean_id(cx)?.clone();
    pull(cx).archive_bean(&id, on, None).await?;
    Ok(back(&view_path(&id), "saved", if on { "Finished" } else { "In use again" }))
}

#[route(POST "./rebuy")]
pub async fn rebuy(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let tz = p.local_tz().await;
    let (y, m, d) = pull_domain::rules::civil_from_days(tz.day(pull_service::now()));
    let b = p.rebuy_bean(bean_id(cx)?, Some(format!("{y:04}-{m:02}-{d:02}")), None).await?;
    Ok(back(&edit_path(&b.row.id), "saved", "New bag of the same coffee. Check the roast date."))
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let id = bean_id(cx)?.clone();
    match pull(cx).delete_bean(&id, None).await {
        Ok(()) => Ok(see_other("/?saved=Deleted")),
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
    while let Some(field) = mp.next_field().await? {
        if field.name() != Some("file") {
            continue;
        }
        let name = field.file_name().unwrap_or("file").to_owned();
        let data = field.bytes().await?;
        if data.is_empty() {
            continue;
        }
        match pull(cx).add_image(&id, data.to_vec(), cutout).await {
            Ok(_) => n += 1,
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
