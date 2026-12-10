//! Two shots side by side: both curves in one weight and one flow chart
//! (this shot solid, the other dashed and muted), aligned at first drops or
//! at the start, and their numbers with the difference.

use topcoat::{
    Result,
    context::Cx,
    router::{module_param, page, query_params},
    view::{View, view},
};

use crate::{
    app::shots::shot_id::{nice_step, secs as secs_label, shot_id},
    ui::{guard, hm, icon, pull, tenths},
};

module_param!(pub other_id: String else bad_request);

#[query_params(error = bad_request)]
#[derive(Clone, Default)]
pub struct AlignQuery {
    /// "start": align at the start of the shot; otherwise at first drops.
    pub align: Option<String>,
}

/// One series, already in chart units (seconds after the alignment point,
/// grams or g/s).
#[derive(Clone)]
struct Series {
    pts: Vec<(f64, f64)>,
    marks: Vec<(f64, &'static str)>,
}

#[topcoat::view::component]
async fn compare_chart(cx: &Cx, title: &'static str, unit: &'static str, a: Series, b: Series, x_min: f64, x_max: f64, zero: Option<&'static str>) -> Result<impl View> {
    let all = a.pts.iter().chain(b.pts.iter());
    let y_lo = all.clone().map(|p| p.1).fold(0.0, f64::min);
    let y_hi = all.map(|p| p.1).fold(f64::MIN, f64::max).max(y_lo + 1.0);
    let ystep = nice_step(y_hi - y_lo, 3.0);
    let y_lo = if y_lo > -0.25 * ystep { 0.0 } else { y_lo };
    let (y_lo, y_hi) = ((y_lo / ystep).floor() * ystep, (y_hi / ystep).ceil() * ystep);
    let span = (x_max - x_min).max(1.0);
    let x = move |v: f64| 100.0 * (v - x_min) / span;
    let y = move |v: f64| 100.0 * (1.0 - (v - y_lo) / (y_hi - y_lo));
    let mut yticks = Vec::new();
    let mut v = y_lo;
    while v <= y_hi + 1e-9 {
        yticks.push((y(v), if ystep < 1.0 { format!("{v:.1}") } else { format!("{v:.0}") }, v.abs() < 1e-9));
        v += ystep;
    }
    let xstep = nice_step(span, 5.0);
    let mut xticks = Vec::new();
    let mut t = (x_min / xstep).ceil() * xstep;
    while t <= x_max + 1e-9 {
        xticks.push((x(t), if t.abs() < 1e-9 { zero.unwrap_or("0").to_owned() } else { format!("{t:.0}") }));
        t += xstep;
    }
    let path = |s: &Series| -> String { s.pts.iter().enumerate().map(|(i, (a, b))| format!("{}{:.2},{:.2}", if i == 0 { "M" } else { "L" }, x(*a), y(*b))).collect() };
    let (pa, pb) = (path(&a), path(&b));
    let marks_a: Vec<(f64, &'static str)> = a.marks.iter().map(|(t, l)| (x(*t), *l)).collect();
    let marks_b: Vec<f64> = b.marks.iter().map(|(t, _)| x(*t)).collect();
    Ok(view! {
        <figure class="chart curve compare" role="img" aria-label=(format!("{title} of both shots, in {unit}"))>
            <figcaption><span class="chart-title">(title)</span>" " <span class="dim">"in " (unit)</span></figcaption>
            <div class="plot">
                <div class="yaxis" aria-hidden="true">
                    for (ty, tl, _) in &yticks { <span style=(format!("top:{ty:.2}%"))>(tl)</span> }
                </div>
                <div class="area">
                    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        for (ty, _, zero) in &yticks { <line class=(if *zero { "grid base" } else { "grid" }) x1="0" x2="100" y1=(*ty) y2=(*ty)></line> }
                        for mx in &marks_b { <line class="marker other" x1=(*mx) x2=(*mx) y1="0" y2="100"></line> }
                        for (mx, _) in &marks_a { <line class="marker" x1=(*mx) x2=(*mx) y1="0" y2="100"></line> }
                        <path class="series other" d=(pb)></path>
                        <path class="series" d=(pa)></path>
                    </svg>
                    for (mx, ml) in &marks_a { <span class=(if *mx > 70.0 { "mark-label end" } else { "mark-label" }) style=(format!("left:{mx:.2}%"))>(*ml)</span> }
                </div>
            </div>
            <div class="xaxis ticks" aria-hidden="true">
                for (tx, tl) in &xticks { <span style=(format!("left:{tx:.2}%"))>(tl)</span> }
            </div>
        </figure>
    })
}

/// The Difference column, read left to right: from this shot to the other
/// (other − this). This 36.0 g, other 38.5 g → "+2.5 g".
fn difference(this: f64, other: f64, unit: &str, digits: usize) -> String {
    signed(other - this, unit, digits)
}

fn signed(v: f64, unit: &str, digits: usize) -> String {
    if v.abs() < 0.5 * 10f64.powi(-(digits as i32)) {
        return "same".into();
    }
    format!("{}{:.*} {unit}", if v > 0.0 { "+" } else { "−" }, digits, v.abs())
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let (aid, bid) = (shot_id(cx)?.clone(), other_id(cx)?.clone());
    let (a, b) = match (p.shot(&aid).await, p.shot(&bid).await) {
        (Ok(a), Ok(b)) if a.deleted_at.is_none() && b.deleted_at.is_none() => (a, b),
        _ => return Err(topcoat::router::error::not_found().into()),
    };
    let (ca, cb) = (p.curve(&aid).await?, p.curve(&bid).await?);
    let tz = p.local_tz().await;
    let today = tz.day(pull_service::now());
    let when = |s: &pull_store::Brew| format!("{}, {}", crate::ui::day_label(tz.day(s.when()), today), hm(&tz, s.when()));
    let fd = |c: &Option<pull_store::CurveRow>| c.as_ref().and_then(|c| c.first_drops_ds);
    let (fda, fdb) = (fd(&ca), fd(&cb));
    let start = query_params::<AlignQuery>(cx)?.align.as_deref() == Some("start");
    // At first drops when both have them; else at the start.
    let at_drops = !start && fda.is_some() && fdb.is_some();
    let off = |f: Option<i64>| if at_drops { f.unwrap_or(0) as f64 / 10.0 } else { 0.0 };
    let (oa, ob) = (off(fda), off(fdb));
    let series = |c: &Option<pull_store::CurveRow>, s: &pull_store::Brew, o: f64, flow: bool| -> Series {
        let Some(c) = c else { return Series { pts: vec![], marks: vec![] } };
        let pts = c.points();
        let data: Vec<(f64, f64)> = if flow {
            pull_domain::curve::flow_series(&pts, c.first_drops_ds.unwrap_or(0)).into_iter().map(|(t, f)| (t as f64 / 10.0 - o, f)).collect()
        } else {
            pts.iter().map(|(t, w)| (*t as f64 / 10.0 - o, *w as f64 / 10.0)).collect()
        };
        let mut marks = Vec::new();
        if let Some(d) = c.first_drops_ds.filter(|_| !at_drops) {
            marks.push((d as f64 / 10.0 - o, "First drops"));
        }
        if s.duration_ds > 0 {
            marks.push((s.duration_ds as f64 / 10.0 - o, "Stop"));
        }
        Series { pts: data, marks }
    };
    let (wa, wb, fa, fb) = (series(&ca, &a, oa, false), series(&cb, &b, ob, false), series(&ca, &a, oa, true), series(&cb, &b, ob, true));
    let xs = wa.pts.iter().chain(wb.pts.iter()).map(|p| p.0);
    let (x_min, x_max) = (xs.clone().fold(f64::MAX, f64::min).min(0.0), xs.fold(f64::MIN, f64::max).max(1.0));
    let has_curves = !wa.pts.is_empty() || !wb.pts.is_empty();

    // The numbers: (label, this, other, difference), rows where both are empty left out.
    let mut rows: Vec<(&'static str, String, String, String)> = Vec::new();
    let mut num = |label: &'static str, va: Option<f64>, vb: Option<f64>, fmt: &dyn Fn(f64) -> String, unit: &str, digits: usize| {
        if va.is_none() && vb.is_none() {
            return;
        }
        let d = match (va, vb) { (Some(x), Some(y)) => difference(x, y, unit, digits), _ => String::new() };
        rows.push((label, va.map(fmt).unwrap_or_else(|| "–".into()), vb.map(fmt).unwrap_or_else(|| "–".into()), d));
    };
    let secs = |v: f64| format!("{v:.1} s");
    let grams = |v: f64| format!("{v:.1} g");
    let gs = |v: f64| format!("{v:.1} g/s");
    let deg = |v: f64| format!("{v:.1} °C");
    let ds = |v: i64| v as f64 / 10.0;
    num("Time", Some(ds(a.duration_ds)), Some(ds(b.duration_ds)), &secs, "s", 1);
    num("First drops", fda.map(ds), fdb.map(ds), &secs, "s", 1);
    num("Drops to stop", fda.map(|d| ds(a.duration_ds - d)), fdb.map(|d| ds(b.duration_ds - d)), &secs, "s", 1);
    num("Dose", a.dose_dg.map(ds), b.dose_dg.map(ds), &grams, "g", 1);
    num("Yield", a.yield_dg.map(ds), b.yield_dg.map(ds), &grams, "g", 1);
    num("Mean flow", ca.as_ref().and_then(|c| c.mean_flow), cb.as_ref().and_then(|c| c.mean_flow), &gs, "g/s", 2);
    num("Peak flow", ca.as_ref().and_then(|c| c.peak_flow), cb.as_ref().and_then(|c| c.peak_flow), &gs, "g/s", 2);
    num("Flow at the end", ca.as_ref().and_then(|c| c.end_flow), cb.as_ref().and_then(|c| c.end_flow), &gs, "g/s", 2);
    num("Boiler", a.boiler_current_c, b.boiler_current_c, &deg, "°C", 1);
    num("Boiler target", a.boiler_target_c, b.boiler_target_c, &deg, "°C", 1);
    // The grind is a setting like dose, so it reads with the numbers, after
    // dose and yield; the setup below lists only things.
    if let Some((ga, gb, d)) = grind_row(&a.grind, &b.grind, a.grinder_id == b.grinder_id) {
        let at = rows.iter().rposition(|r| r.0 == "Yield" || r.0 == "Dose").map_or(rows.len(), |i| i + 1);
        rows.insert(at, ("Grind", ga, gb, d));
    }
    // The setup in words, below the numbers: (label, this, other). A plain
    // value is one step without a setting, so prep and the rest share one
    // look; items empty on both are left out.
    let one = |v: String| -> Vec<pull_store::PrepStep> {
        if v.is_empty() { Vec::new() } else { vec![pull_store::PrepStep { tool_id: String::new(), name: v, setting: String::new() }] }
    };
    let pb = |s: &pull_store::Brew| s.pre_brew().map(|(i, o)| format!("{} + {} s", secs_label(i), secs_label(o))).unwrap_or_default();
    let bean = |s: &pull_store::Brew| s.bean_name.clone().unwrap_or_default();
    let setup: Vec<(&'static str, Vec<pull_store::PrepStep>, Vec<pull_store::PrepStep>)> = vec![
        ("Puck prep", a.prep(), b.prep()),
        ("Grinder", one(a.grinder_name.clone().unwrap_or_default()), one(b.grinder_name.clone().unwrap_or_default())),
        ("Pre-brew", one(pb(&a)), one(pb(&b))),
        ("Bean", one(bean(&a)), one(bean(&b))),
    ]
    .into_iter()
    .filter(|(_, x, y)| !x.is_empty() || !y.is_empty())
    .collect();

    let here = format!("/shots/{aid}/compare/{bid}");
    let (when_a, when_b) = (when(&a), when(&b));
    Ok(view! {
        <main id="main" class="compare-page">
            <a class="back" href=(format!("/shots/{aid}"))>icon(name: "back") "Shot"</a>
            <div class="page-head"><h1>"Compare"</h1>
                <div class="head-actions"><a class="pill" href=(format!("/shots/{aid}/compare")) data-sheet-url=(format!("/shots/{aid}/compare"))>icon(name: "compare") <span class="lbl">"Another shot"</span></a></div>
            </div>
            <div class="compare-legend">
                <a href=(format!("/shots/{aid}"))><span class="swatch this"></span>(&when_a) " · " (tenths(a.duration_ds)) " s"</a>
                <a href=(format!("/shots/{bid}"))><span class="swatch other"></span>(&when_b) " · " (tenths(b.duration_ds)) " s"</a>
            </div>
            if has_curves {
                <section class="card">
                    <nav class="seg range align" aria-label="Align">
                        <a href=(&here) aria-current=(at_drops.then_some("page"))>"At first drops"</a>
                        <a href=(format!("{here}?align=start")) aria-current=((!at_drops).then_some("page"))>"At start"</a>
                    </nav>
                    if !at_drops && !start { <p class="help">"One of the shots has no first drops, so both start at 0."</p> }
                    <div class="compare-charts">
                        compare_chart(title: "Weight", unit: "g", a: wa.clone(), b: wb.clone(), x_min: x_min, x_max: x_max, zero: if at_drops { Some("drops") } else { None })
                        compare_chart(title: "Flow", unit: "g/s", a: fa.clone(), b: fb.clone(), x_min: x_min, x_max: x_max, zero: if at_drops { Some("drops") } else { None })
                    </div>
                </section>
            } else {
                <p class="secondary">"Neither shot has a weight curve; the numbers are below."</p>
            }
            <section class="card">
                <table class="stat-table compare-table">
                    <thead><tr><th scope="col"></th><th scope="col"><span class="swatch this"></span>"This"</th><th scope="col"><span class="swatch other"></span>"Other"</th><th scope="col">"Difference"</th></tr></thead>
                    <tbody>
                        for (label, va, vb, d) in &rows {
                            <tr><th scope="row">(*label)</th><td class=(wrap(label))>(va)</td><td class=(wrap(label))>(vb)</td><td class="diff">(d)</td></tr>
                        }
                    </tbody>
                </table>
                if !setup.is_empty() {
                    <div class="setup">
                        <h2 class="setup-title">"Setup"</h2>
                        <dl>
                            for (label, va, vb) in &setup {
                                if va == vb {
                                    <div class="setup-item same">
                                        <dt>(*label)</dt>
                                        <dd>prep_steps(steps: va.clone())</dd>
                                        <dd class="diff">"same"</dd>
                                    </div>
                                } else {
                                    <div class="setup-item">
                                        <dt>(*label)</dt>
                                        <dd class="side"><span class="swatch this"></span><span class="visually-hidden">"This shot: "</span>prep_steps(steps: va.clone())</dd>
                                        <dd class="side"><span class="swatch other"></span><span class="visually-hidden">"Other shot: "</span>prep_steps(steps: vb.clone())</dd>
                                    </div>
                                }
                            }
                        </dl>
                    </div>
                }
            </section>
        </main>
    })
}

/// A shot's prep steps, one per line, the setting muted; "–" for none.
#[topcoat::view::component]
async fn prep_steps(cx: &Cx, steps: Vec<pull_store::PrepStep>) -> Result<impl View> {
    Ok(view! {
        if steps.is_empty() {
            "–"
        } else {
            <ol class="prep-list">
                for st in &steps {
                    <li><span>(&st.name)</span> if !st.setting.is_empty() { <span class="muted">(&st.setting)</span> }</li>
                }
            </ol>
        }
    })
}

/// The grind is free text ("18", "2 turns"), so its cells may wrap.
fn wrap(label: &str) -> Option<&'static str> {
    (label == "Grind").then_some("wrap")
}

/// The grind row as (this, other, difference); None when neither shot has a
/// grind. A grind is "same" only on the same grinder, so on two grinders the
/// difference stays empty (the Grinder line below shows both). On one
/// grinder, numbers ("18", "18.5", "2,5") differ by as many decimals as the
/// finer of the two; words are "same" or nothing.
fn grind_row(a: &str, b: &str, one_grinder: bool) -> Option<(String, String, String)> {
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() && b.is_empty() {
        return None;
    }
    let num = |g: &str| -> Option<(f64, usize)> {
        let n = g.replace(',', ".");
        let v: f64 = n.parse().ok().filter(|v: &f64| v.is_finite())?;
        Some((v, n.split_once('.').map_or(0, |(_, f)| f.len())))
    };
    let d = if !one_grinder || a.is_empty() || b.is_empty() {
        String::new()
    } else if let (Some((x, dx)), Some((y, dy))) = (num(a), num(b)) {
        signed(y - x, "", dx.max(dy)).trim_end().to_string()
    } else if a == b {
        "same".into()
    } else {
        String::new()
    };
    let show = |g: &str| if g.is_empty() { "–".to_string() } else { g.to_string() };
    Some((show(a), show(b), d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difference_reads_from_this_to_the_other() {
        assert_eq!(difference(36.0, 38.5, "g", 1), "+2.5 g");
        assert_eq!(difference(38.5, 36.0, "g", 1), "−2.5 g");
        assert_eq!(difference(29.0, 29.04, "s", 1), "same");
    }

    #[test]
    fn the_grind_differs_only_on_one_grinder() {
        let d = |a: &str, b: &str, one: bool| grind_row(a, b, one).map(|(_, _, d)| d);
        assert_eq!(d("18", "18.5", true), Some("+0.5".into()));
        assert_eq!(d("2,5", "2", true), Some("−0.5".into()));
        assert_eq!(d("18", "18", true), Some("same".into()));
        assert_eq!(d("2 turns", "2 turns", true), Some("same".into()));
        assert_eq!(d("2 turns", "18", true), Some(String::new()));
        assert_eq!(d("18", "18.5", false), Some(String::new()));
        assert_eq!(d("18", "", true), Some(String::new()));
        assert_eq!(d("", "", true), None);
        assert_eq!(grind_row("", "18", true).map(|(a, b, _)| (a, b)), Some(("–".into(), "18".into())));
    }
}
