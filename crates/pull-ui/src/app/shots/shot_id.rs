//! One shot, to look at. Editing is on `./edit`.

pub mod compare;
pub mod edit;

use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, module_param, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{back, file_url, guard, icon, notices, pull, quick_rating, tenths, user_error},
};

module_param!(pub shot_id: String else bad_request);

/// How the shot ended. The hub only knows how it stopped (pull-hub's
/// `stopped_by`: stopper, paddle, hub); `source` paddle/hub on a hub shot
/// is that stop, not who started it.
pub fn ended_label(source: Option<&str>, ended: Option<&str>) -> &'static str {
    match (ended, source) {
        (Some("auto"), _) => "Automatic",
        (Some("manual"), Some("paddle")) => "Paddle",
        (Some("manual"), Some("hub")) => "Hold to stop",
        (Some("manual"), _) => "By hand",
        _ => "–",
    }
}

/// Where the shot came from, one line (the app's `WebShot.sourceLabel`).
/// A hub shot without `source` (firmware that sends only `stopped_by`
/// "stopper") is still the hub's.
pub fn source_label(source: Option<&str>, device_name: Option<&str>, kind: Option<&str>, platform: Option<&str>) -> String {
    let name = device_name.map(str::trim).filter(|n| !n.is_empty());
    let app = crate::ui::apple_platform_label(platform).or(name);
    match source {
        Some("phone") => app.unwrap_or("Pull app").to_owned(),
        // The hub by its name, like an app by its platform.
        None if kind == Some("hub") => name.unwrap_or("Hub").to_owned(),
        Some("hub") => name.unwrap_or("Hub").to_owned(),
        Some("paddle") => name.map(|n| format!("Paddle · saved by {n}")).unwrap_or_else(|| "Paddle".into()),
        // Typed in: on the web, or in the app (POST /api/v1/shots/manual).
        _ => match app {
            Some(a) => format!("By hand · on {a}"),
            None => "By hand · on the web".into(),
        },
    }
}

/// A nice step (1 / 2 / 5 × 10^k) for about `n` gridlines up to `max`.
pub(crate) fn nice_step(max: f64, n: f64) -> f64 {
    let raw = (max / n).max(1e-6);
    let mag = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag)
}

/// One series over the shot's clock: a line in an SVG stretched to the plot,
/// gridlines, dashed markers (first drops, the stop), and hover points once
/// a second. One series per chart: weight and flow get a chart each.
#[topcoat::view::component]
pub(crate) async fn curve_chart(cx: &Cx, title: &'static str, unit: &'static str, pts: Vec<(f64, f64)>, x_max: f64, markers: Vec<(f64, String)>, tips: Vec<(f64, f64, String)>, bands: Vec<(f64, f64, &'static str, &'static str)>) -> Result<impl View> {
    let y_lo = pts.iter().map(|p| p.1).fold(0.0, f64::min);
    let y_hi = pts.iter().map(|p| p.1).fold(f64::MIN, f64::max).max(y_lo + 1.0);
    let ystep = nice_step(y_hi - y_lo, 3.0);
    // Scale noise around zero doesn't earn a gridline below it.
    let y_lo = if y_lo > -0.25 * ystep { 0.0 } else { y_lo };
    let (y_lo, y_hi) = ((y_lo / ystep).floor() * ystep, (y_hi / ystep).ceil() * ystep);
    let x_max = x_max.max(1.0);
    let x = move |v: f64| 100.0 * v / x_max;
    let y = move |v: f64| 100.0 * (1.0 - (v - y_lo) / (y_hi - y_lo));
    let mut yticks = Vec::new();
    let mut v = y_lo;
    while v <= y_hi + 1e-9 {
        yticks.push((y(v), if ystep < 1.0 { format!("{v:.1}") } else { format!("{v:.0}") }, v.abs() < 1e-9));
        v += ystep;
    }
    let xstep = nice_step(x_max, 5.0);
    let mut xticks = Vec::new();
    let mut t = 0.0;
    while t <= x_max + 1e-9 {
        xticks.push((x(t), format!("{t:.0}")));
        t += xstep;
    }
    let line: String = pts.iter().enumerate().map(|(i, (a, b))| format!("{}{:.2},{:.2}", if i == 0 { "M" } else { "L" }, x(*a), y(*b))).collect();
    // A label near the right edge hangs to the left of its line.
    let marks: Vec<(f64, String, bool)> = markers.into_iter().map(|(t, l)| (x(t), l, x(t) > 70.0)).collect();
    // Pre-brewing phases behind the curve: (left %, width %, label, class);
    // a label only where it fits.
    let bands: Vec<(f64, f64, &'static str, &'static str)> = bands.into_iter().filter(|(a, b, _, _)| b > a).map(|(a, b, l, c)| (x(a), x(b.min(x_max)) - x(a), l, c)).collect();
    let dots: Vec<(String, String)> = tips.iter().map(|(a, b, l)| (format!("left:{:.2}%;top:{:.2}%", x(*a), y(*b)), l.clone())).collect();
    Ok(view! {
        <figure class="chart curve" role="img" aria-label=(format!("{title} over time, in {unit}"))>
            <figcaption><span class="chart-title">(title)</span>" " <span class="dim">"in " (unit)</span></figcaption>
            <div class="plot">
                <div class="yaxis" aria-hidden="true">
                    for (ty, tl, _) in &yticks { <span style=(format!("top:{ty:.2}%"))>(tl)</span> }
                </div>
                <div class="area">
                    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        for (bx, bw, _, bc) in &bands { <rect class=(format!("band {bc}")) x=(format!("{bx:.2}")) y="0" width=(format!("{bw:.2}")) height="100"></rect> }
                        for (ty, _, zero) in &yticks { <line class=(if *zero { "grid base" } else { "grid" }) x1="0" x2="100" y1=(*ty) y2=(*ty)></line> }
                        for (mx, _, _) in &marks { <line class="marker" x1=(*mx) x2=(*mx) y1="0" y2="100"></line> }
                        <path class="series" d=(line)></path>
                    </svg>
                    for (bx, bw, bl, _) in &bands {
                        // The long label where it fits, else a short one.
                        if *bw >= 9.0 { <span class="band-label" style=(format!("left:{bx:.2}%;width:{bw:.2}%"))>(bl)</span> }
                        else if *bw >= 4.0 { <span class="band-label" style=(format!("left:{bx:.2}%;width:{bw:.2}%"))>(if *bl == "Water on" { "On" } else { "" })</span> }
                    }
                    for (mx, ml, end) in &marks { <span class=(if *end { "mark-label end" } else { "mark-label" }) style=(format!("left:{mx:.2}%"))>(ml)</span> }
                    for (style, label) in &dots {
                        <span class="pt ghost" style=(style) data-tip=(label)><span class="dot"></span></span>
                    }
                </div>
            </div>
            <div class="xaxis ticks" aria-hidden="true">
                for (tx, tl) in &xticks { <span style=(format!("left:{tx:.2}%"))>(tl)</span> }
            </div>
        </figure>
    })
}

/// 30 → "3", 15 → "1.5".
#[cfg(test)]
mod tests {
    use super::source_label;

    #[test]
    fn source_reads_like_the_app() {
        assert_eq!(source_label(Some("phone"), Some("Manu's Watch"), Some("phone"), Some("watch")), "Apple Watch");
        assert_eq!(source_label(Some("phone"), Some("Old phone"), Some("phone"), None), "Old phone");
        assert_eq!(source_label(Some("phone"), None, Some("phone"), None), "Pull app");
        assert_eq!(source_label(Some("hub"), Some("Kitchen"), Some("hub"), None), "Kitchen");
        assert_eq!(source_label(Some("hub"), None, Some("hub"), None), "Hub");
        assert_eq!(source_label(Some("paddle"), Some("Kitchen"), Some("hub"), None), "Paddle · saved by Kitchen");
        assert_eq!(source_label(Some("paddle"), None, Some("hub"), None), "Paddle");
        assert_eq!(source_label(None, None, None, None), "By hand · on the web");
        assert_eq!(source_label(None, Some("iPhone 16"), Some("phone"), Some("iphone")), "By hand · on iPhone");
        assert_eq!(source_label(None, Some("Old phone"), Some("phone"), None), "By hand · on Old phone");
        assert_eq!(source_label(None, Some("Kitchen"), Some("hub"), None), "Kitchen");
    }
}

pub(crate) fn secs(ds: i64) -> String {
    if ds % 10 == 0 { (ds / 10).to_string() } else { tenths(ds) }
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = shot_id(cx)?.clone();
    let s = match p.shot(&id).await {
        Ok(s) if s.deleted_at.is_none() => s,
        _ => return Err(topcoat::router::error::not_found().into()),
    };
    let tz = p.local_tz().await;
    let bean = match &s.bean_id {
        Some(b) => p.bean(b).await.ok(),
        None => None,
    };
    let msg = query_params::<Msg>(cx)?.clone();
    let when = crate::dates::Dated::at(&tz, s.when());
    let curve = p.curve(&id).await?;
    let pts: Vec<(i64, i64)> = curve.as_ref().map(|c| c.points()).unwrap_or_default();
    let flow: Vec<(i64, f64)> = curve.as_ref().map(|c| pull_domain::curve::flow_series(&pts, c.first_drops_ds.unwrap_or(0))).unwrap_or_default();
    let x_max = pts.last().map(|p| p.0 as f64 / 10.0).unwrap_or(0.0);
    let flow_at = |t: i64| flow.iter().min_by_key(|(u, _)| (u - t).abs()).map(|(_, f)| *f);
    // Hover points about once a second.
    let w_tips: Vec<(f64, f64, String)> = pts
        .iter()
        .scan(-10i64, |last, (t, w)| Some(if *t - *last >= 10 { *last = *t; Some((*t, *w)) } else { None }))
        .flatten()
        .map(|(t, w)| {
            let f = flow_at(t).filter(|_| curve.as_ref().and_then(|c| c.first_drops_ds).is_some_and(|d| t >= d)).map(|f| format!(" · {f:.1} g/s")).unwrap_or_default();
            (t as f64 / 10.0, w as f64 / 10.0, format!("{} s · {} g{f}", tenths(t), tenths(w)))
        })
        .collect();
    let f_tips: Vec<(f64, f64, String)> = flow.iter().step_by(10).map(|(t, f)| (*t as f64 / 10.0, *f, format!("{} s · {f:.1} g/s", tenths(*t)))).collect();
    // The flow numbers end at the stop; what follows is the drip.
    let stop: Vec<(f64, String)> =
        (curve.is_some() && s.duration_ds > 0 && (s.duration_ds as f64 / 10.0) < x_max - 0.5).then(|| (s.duration_ds as f64 / 10.0, format!("Stop {} s", tenths(s.duration_ds)))).into_iter().collect();
    let markers: Vec<(f64, String)> = curve.as_ref().and_then(|c| c.first_drops_ds).map(|d| (d as f64 / 10.0, format!("First drops {} s", tenths(d)))).into_iter().chain(stop.iter().cloned()).collect();
    let fmt_flow = |f: Option<f64>| f.map(|f| format!("{f:.1} g/s")).unwrap_or_else(|| "–".into());
    // Pump on 0..in, pause in..in+out, on the shot clock.
    let bands: Vec<(f64, f64, &'static str, &'static str)> = s
        .pre_brew()
        .filter(|_| curve.is_some())
        .map(|(i, o)| vec![(0.0, i as f64 / 10.0, "Water on", "on"), (i as f64 / 10.0, (i + o) as f64 / 10.0, "Pause", "pause")])
        .unwrap_or_default();
    // The three figures: yield ÷ dose for the ratio, left out without either.
    let ratio_n = match (s.yield_dg, s.dose_dg) {
        (Some(y), Some(d)) if d > 0 => Some(format!("{:.1}", y as f64 / d as f64)),
        _ => None,
    };
    let pre_line = s.pre_brew().map(|(i, _)| format!("pre-brew {} s", secs(i)));
    let pre_label = s.pre_brew().map(|(i, o)| format!("{} + {} s", secs(i), secs(o)));
    let prep = s.prep();
    // Compare opens on the shot before this one (of the same bean when it
    // has one, else any); the comparison's "Another shot" picks a different
    // one. With no earlier shot, Compare opens the choice.
    let before = Some((s.when(), s.id.clone()));
    let mut previous = match &s.bean_id {
        Some(b) => p.shots(&pull_store::ShotQuery { bean_id: Some(b.clone()), before: before.clone(), limit: 1 }).await?.into_iter().next(),
        None => None,
    };
    if previous.is_none() {
        previous = p.shots(&pull_store::ShotQuery { bean_id: None, before, limit: 1 }).await?.into_iter().next();
    }
    let compare_href = match &previous {
        Some(prev) => format!("/shots/{id}/compare/{}", prev.id),
        None => format!("/shots/{id}/compare"),
    };
    Ok(view! {
        <main id="main" class="detail-page">
            <div class="page-head detail-head">
                <a class="back" href="/brews">icon(name: "back") "Brews"</a>
                <h1 class="visually-hidden">"Shot, " (&when.text)</h1>
                <div class="head-actions">
                    <a class="pill keep-label" href=(&compare_href) data-sheet-url=(previous.is_none().then(|| format!("/shots/{id}/compare")))>icon(name: "compare") <span class="lbl">"Compare"</span></a>
                    <a class="pill keep-label" href=(format!("/shots/{id}/edit"))>icon(name: "edit") <span class="lbl">"Edit"</span></a>
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class=(if curve.is_some() { "shot-detail two-col" } else { "shot-detail no-curve" })>
              <div class="col-a">
                <div class="head">
                    // Time, Yield, Ratio: a label, the value (pull.js counts it
                    // up once), and what it's measured against.
                    <div class="shot-figures">
                        <div class="fig">
                            <span class="label">"Time"</span>
                            <span class="num-unit big" aria-label=(format!("{} seconds", tenths(s.duration_ds)))><span class="n" data-count="">(tenths(s.duration_ds))</span><span class="unit">"s"</span></span>
                            if let Some(pl) = &pre_line { <span class="ctx">(pl)</span> }
                        </div>
                        <div class="fig">
                            <span class="label">"Yield"</span>
                            if let Some(y) = s.yield_dg {
                                <span class="num-unit big" aria-label=(format!("{} grams", tenths(y)))><span class="n" data-count="">(tenths(y))</span><span class="unit">"g"</span></span>
                            } else {
                                <span class="num-unit big" aria-label="Yield unknown"><span class="n dim">"–"</span></span>
                            }
                            if let Some(t) = s.target_g { <span class="ctx">"goal " (t) " g"</span> }
                        </div>
                        if let Some(r) = &ratio_n {
                            <div class="fig">
                                <span class="label">"Ratio"</span>
                                <span class="num-unit big" aria-label=(format!("1 to {r}"))><span class="pre">"1:"</span><span class="n" data-count="">(r)</span></span>
                                if let Some(d) = s.dose_dg { <span class="ctx">(tenths(d)) " g in"</span> }
                            </div>
                        }
                    </div>
                    <div class="shot-meta">
                        <span class="secondary">crate::dates::when(d: when.clone())</span>
                        quick_rating(action: format!("/shots/{}/rating", s.id), rating: s.rating.unwrap_or(0))
                    </div>
                </div>
                if let Some(b) = &bean {
                    <a class="card bean-mini link" href=(format!("/beans/{}", b.row.id))>
                        <div class="t">
                            if let (Some(cid), Some(sha)) = (&b.cutout_id, &b.cutout_sha) { <img src=(file_url(cid, sha, "hub")) alt=""> }
                            else if let (Some(cid), Some(sha)) = (&b.cover_id, &b.cover_sha) { <img src=(file_url(cid, sha, "thumb")) alt=""> }
                        </div>
                        <div class="grow">
                            <div class="name">(&b.row.name)</div>
                            if let Some(r) = &b.roaster_name { <div class="secondary">(r)</div> }
                        </div>
                        icon(name: "next")
                    </a>
                }
                <div class="card rows rows-top">
                    <div class="r"><span class="l">"Dose"</span><span>(s.dose_dg.map(|d| format!("{} g", tenths(d))).unwrap_or_else(|| "–".into()))</span></div>
                    <div class="r"><span class="l">"Grind"</span><span>
                        (if s.grind.is_empty() { "–".to_owned() } else { s.grind.clone() })
                        if let Some(g) = &s.grinder_name { <span class="muted">" · " (g)</span> }
                    </span></div>
                    if !prep.is_empty() {
                        <div class="r r-top"><span class="l">"Puck prep"</span>
                            <ol class="prep-list">
                                for st in &prep {
                                    <li><span>(&st.name)</span> if !st.setting.is_empty() { <span class="muted">(&st.setting)</span> }</li>
                                }
                            </ol>
                        </div>
                    }
                    if let Some(pl) = &pre_label { <div class="r"><span class="l">"Pre-brew"</span><span>(pl)</span></div> }
                    if s.boiler_current_c.is_some() || s.boiler_target_c.is_some() {
                        <div class="r"><span class="l">"Boiler"</span><span>
                            (s.boiler_current_c.map(|c| format!("{c:.1} °C")).unwrap_or_else(|| "–".into()))
                            if let Some(t) = s.boiler_target_c { <span class="secondary">" (target " (format!("{t:.1}")) ")"</span> }
                        </span></div>
                    }
                    <div class="r"><span class="l">"Source"</span><span>(source_label(s.source.as_deref(), s.device_id.as_ref().and(s.device_name.as_deref()), s.device_kind.as_deref(), s.device_platform.as_deref()))</span></div>
                    if s.source.is_some() || s.device_kind.as_deref() == Some("hub") {
                        <div class="r"><span class="l">"Ended"</span><span>(ended_label(s.source.as_deref(), s.ended.as_deref()))</span></div>
                    }
                </div>
                if !s.note.is_empty() {
                    <div class="card shot-note"><span class="label">"Note"</span><p class="note">(&s.note)</p></div>
                }
              </div>
              <div class="col-b">
                if let Some(c) = &curve {
                    <section class="card curves">
                        curve_chart(title: "Weight", unit: "g", pts: pts.iter().map(|(t, w)| (*t as f64 / 10.0, *w as f64 / 10.0)).collect(), x_max: x_max, markers: markers.clone(), tips: w_tips.clone(), bands: bands.clone())
                        if flow.len() >= 2 {
                            curve_chart(title: "Flow", unit: "g/s", pts: flow.iter().map(|(t, f)| (*t as f64 / 10.0, *f)).collect(), x_max: x_max, markers: stop.clone(), tips: f_tips.clone(), bands: bands.clone())
                        }
                        <div class="rows">
                            <div class="r"><span class="l">"First drops" if s.pre_brew().is_some() { <span class="secondary">" after pre-brew"</span> }</span>
                                <span>(c.first_drops_ds.map(|d| format!("{} s", tenths(d))).unwrap_or_else(|| "–".into()))
                                    if let Some(w) = c.prebrew_dg { <span class="secondary">" · " (tenths(w)) " g during pre-brew"</span> }</span>
                            </div>
                            if let Some(d) = c.first_drops_ds.filter(|d| s.duration_ds > *d) {
                                <div class="r"><span class="l">"Drops to stop"</span><span>(format!("{} s", tenths(s.duration_ds - d)))</span></div>
                            }
                            <div class="r"><span class="l">"Mean flow"</span><span>(fmt_flow(c.mean_flow))</span></div>
                            <div class="r"><span class="l">"Peak flow"</span><span>(fmt_flow(c.peak_flow))</span></div>
                            <div class="r"><span class="l">"Flow at the end"</span><span>(fmt_flow(c.end_flow))</span></div>
                            <div class="r"><span class="l">"Samples"</span>
                                <span>
                                    if c.samples_total > c.n { <span class=(if (c.samples_total - c.n) * 20 > c.samples_total { "dot amber" } else { "dot green" })></span> }
                                    (c.n) " of " (c.samples_total)
                                    if c.samples_total > c.n { <span class="muted">" · " (c.samples_total - c.n) " lost over Bluetooth"</span> }
                                </span>
                            </div>
                        </div>
                    </section>
                }
              </div>
            </div>
        </main>
    })
}

#[derive(serde::Deserialize)]
pub struct RatingForm {
    #[serde(default)]
    rating: String,
}

/// The quick rating on the shot page: 1–5, 0 clears.
#[route(POST "./rating")]
pub async fn rate(cx: &Cx, Form(f): Form<RatingForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = shot_id(cx)?.clone();
    let here = format!("/shots/{id}");
    let Ok(r) = f.rating.trim().parse::<i64>() else {
        return Ok(back(&here, "error", "Pick a rating from 1 to 5"));
    };
    let rating = (r > 0).then_some(r);
    let edit = pull_store::BrewEdit { rating: Some(rating), ..Default::default() };
    match pull(cx).edit_shot(&id, &edit, None).await {
        Ok(_) => Ok(back(&here, "saved", if rating.is_some() { "Rated" } else { "Rating cleared" })),
        Err(e) => Ok(back(&here, "error", &user_error(e)?)),
    }
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let t = pull(cx).delete_shot_undoable(shot_id(cx)?).await?;
    Ok(crate::ui::undoable("/brews", &t))
}
