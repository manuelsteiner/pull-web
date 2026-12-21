//! One brew, to look at: a filter brew here, a shot in `shot`. Editing
//! is on `./edit`; shots compare on `./compare`.

pub mod compare;
pub mod edit;
pub mod shot;

use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::SeeOther, module_param, page, query_params, route},
    view::{View, ViewExt, view},
};

use crate::{
    app::{Msg, brews::brew_id::shot::curve_chart},
    ui::{back, file_url, guard, icon, notices, pull, quick_rating, tenths, user_error},
};

module_param!(pub brew_id: String else bad_request);

/// "250" for 250.0 g, "15.5" otherwise.
pub fn grams(dg: i64) -> String {
    tenths(dg).trim_end_matches(".0").to_owned()
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let id = brew_id(cx)?.clone();
    let s = match p.brew(&id).await {
        Ok(s) if s.deleted_at.is_none() && s.is_shot() => return Ok(shot::page(cx, id).await?.boxed()),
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
    let method = pull_domain::brew::Method::parse(&s.method).unwrap_or(pull_domain::brew::Method::Other);
    let curve = p.curve(&id).await?;
    let pts: Vec<(i64, i64)> = curve.as_ref().map(|c| c.points()).unwrap_or_default();
    let facts = pull_domain::brew::facts(&pts, s.duration_ds);
    let pour_rate: Vec<(i64, f64)> = if curve.is_some() { pull_domain::curve::flow_series(&pts, 0) } else { Vec::new() };
    let x_max = pts.last().map(|p| p.0 as f64 / 10.0).unwrap_or(0.0);
    let clock = |ds: i64| pull_domain::brew::clock(ds);
    let w_tips: Vec<(f64, f64, String)> = pts
        .iter()
        .scan(-10i64, |last, (t, w)| Some(if *t - *last >= 10 { *last = *t; Some((*t, *w)) } else { None }))
        .flatten()
        .map(|(t, w)| (t as f64 / 10.0, w as f64 / 10.0, format!("{} · {} g", clock(t), tenths(w))))
        .collect();
    let r_tips: Vec<(f64, f64, String)> = pour_rate.iter().step_by(10).map(|(t, f)| (*t as f64 / 10.0, *f, format!("{} · {f:.1} g/s", clock(*t)))).collect();
    // The pours behind the curve, the taps and the stop as markers.
    let bands: Vec<(f64, f64, &'static str, &'static str)> = facts
        .pours
        .iter()
        .enumerate()
        .map(|(i, p)| (p.start_ds as f64 / 10.0, p.end_ds as f64 / 10.0, if i == 0 && facts.bloom.is_some() { "Bloom" } else { "Pour" }, "pour"))
        .collect();
    let marks: Vec<(i64, String)> = curve.as_ref().map(|c| c.marks()).unwrap_or_default();
    let stop: Vec<(f64, String)> =
        (curve.is_some() && s.duration_ds > 0 && (s.duration_ds as f64 / 10.0) < x_max - 0.5).then(|| (s.duration_ds as f64 / 10.0, format!("Stop {}", clock(s.duration_ds)))).into_iter().collect();
    let markers: Vec<(f64, String)> = marks.iter().map(|(t, k)| (*t as f64 / 10.0, pull_domain::brew::mark_label(k).to_owned())).chain(stop.iter().cloned()).collect();
    let fmt_rate = |f: Option<f64>| f.map(|f| format!("{f:.1} g/s")).unwrap_or_else(|| "–".into());
    let ratio = pull_domain::brew::water_ratio(s.water_dg, s.dose_dg).map(|r| format!("{r:.1}"));
    let prep = s.prep();
    let time_text = clock(s.duration_ds);
    let (time_n, time_unit) = match time_text.strip_suffix(" s") {
        Some(n) => (n.to_owned(), "s"),
        None => (time_text.clone(), ""),
    };
    let source = shot::source_label(s.source.as_deref(), s.device_id.as_ref().and(s.device_name.as_deref()), s.device_kind.as_deref(), s.device_platform.as_deref());
    Ok(view! {
        <main id="main" class="detail-page mode-brew">
            <div class="page-head detail-head">
                <a class="back" href="/brews">icon(name: "back") "Brews"</a>
                <h1 class="visually-hidden">(method.label()) ", " (&when.text)</h1>
                <div class="head-actions">
                    <a class="pill keep-label" href=(format!("/brews/{id}/edit"))>icon(name: "edit") <span class="lbl">"Edit"</span></a>
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class=(if curve.is_some() { "shot-detail two-col" } else { "shot-detail no-curve" })>
              <div class="col-a">
                <div class="head">
                    <div class="shot-figures">
                        <div class="fig">
                            <span class="label">"Time"</span>
                            <span class="num-unit big" aria-label=(time_text.clone())><span class="n">(time_n)</span> if !time_unit.is_empty() { <span class="unit">(time_unit)</span> }</span>
                            if let Some(d) = facts.drawdown_ds { <span class="ctx">"drawdown " (clock(d))</span> }
                        </div>
                        <div class="fig">
                            <span class="label">"Water"</span>
                            if let Some(w) = s.water_dg {
                                <span class="num-unit big" aria-label=(format!("{} grams", grams(w)))><span class="n" data-count="">(grams(w))</span><span class="unit">"g"</span></span>
                            } else {
                                <span class="num-unit big" aria-label="Water unknown"><span class="n dim">"–"</span></span>
                            }
                            if let Some(t) = s.water_temp_c { <span class="ctx">(format!("{t:.0}")) " °C"</span> }
                        </div>
                        if let Some(r) = &ratio {
                            <div class="fig">
                                <span class="label">"Ratio"</span>
                                <span class="num-unit big" aria-label=(format!("1 to {r}"))><span class="pre">"1:"</span><span class="n" data-count="">(r)</span></span>
                                if let Some(d) = s.dose_dg { <span class="ctx">(grams(d)) " g in"</span> }
                            </div>
                        }
                    </div>
                    <div class="shot-meta">
                        <span class="secondary">crate::dates::when(d: when.clone())</span>
                        quick_rating(action: format!("/brews/{}/rating", s.id), rating: s.rating.unwrap_or(0))
                    </div>
                </div>
                if let Some(b) = &bean {
                    <a class="card bean-mini link" href=(format!("/beans/{}", b.row.id))>
                        <div class="t">
                            if let (Some(cid), Some(sha)) = (&b.cutout_id, &b.cutout_sha) { <img class="cutout" src=(file_url(cid, sha, "hub")) alt=""> }
                            else if let (Some(cid), Some(sha)) = (&b.cover_id, &b.cover_sha) { <img class="photo" src=(file_url(cid, sha, "thumb")) alt=""> }
                        </div>
                        <div class="grow">
                            <div class="name">(&b.row.name)</div>
                            if let Some(r) = &b.roaster_name { <div class="secondary">(r)</div> }
                        </div>
                        icon(name: "next")
                    </a>
                }
                <div class="card rows rows-top">
                    <div class="r"><span class="l">"Method"</span><span>(method.label()) if let Some(w) = &s.brewer_name { <span class="muted">" · " (w)</span> }</span></div>
                    <div class="r"><span class="l">"Dose"</span><span>(s.dose_dg.map(|d| format!("{} g", tenths(d))).unwrap_or_else(|| "–".into()))</span></div>
                    <div class="r"><span class="l">"Grind"</span><span>
                        (if s.grind.is_empty() { "–".to_owned() } else { s.grind.clone() })
                        if let Some(g) = &s.grinder_name { <span class="muted">" · " (g)</span> }
                    </span></div>
                    if let Some(y) = s.yield_dg { <div class="r"><span class="l">"In the cup"</span><span>(tenths(y)) " g"</span></div> }
                    if !prep.is_empty() {
                        <div class="r r-top"><span class="l">"Prep"</span>
                            <ol class="prep-list">
                                for st in &prep {
                                    <li><span>(&st.name)</span> if !st.setting.is_empty() { <span class="muted">(&st.setting)</span> }</li>
                                }
                            </ol>
                        </div>
                    }
                    if let Some(k) = &s.kettle_name { <div class="r"><span class="l">"Kettle"</span><span>(k) if let Some(t) = s.water_temp_c { <span class="muted">" · " (format!("{t:.1}")) " °C"</span> }</span></div> }
                    if let Some(r) = &s.recipe_name { <div class="r"><span class="l">"Recipe"</span><span>(r)</span></div> }
                    <div class="r"><span class="l">"Source"</span><span>(source)</span></div>
                </div>
                if !s.recipe.trim().is_empty() {
                    <div class="card shot-note">
                        <span class="label">"Recipe as brewed"</span>
                        <p class="note recipe-text">(&s.recipe)</p>
                    </div>
                }
                if !s.note.is_empty() {
                    <div class="card shot-note"><span class="label">"Note"</span><p class="note">(&s.note)</p></div>
                }
              </div>
              <div class="col-b">
                if let Some(c) = &curve {
                    <section class="card curves">
                        curve_chart(title: "Water poured", unit: "g", pts: pts.iter().map(|(t, w)| (*t as f64 / 10.0, (*w).max(0) as f64 / 10.0)).collect(), x_max: x_max, markers: markers.clone(), tips: w_tips.clone(), bands: bands.clone())
                        if pour_rate.len() >= 2 {
                            curve_chart(title: "Pour rate", unit: "g/s", pts: pour_rate.iter().map(|(t, f)| (*t as f64 / 10.0, *f)).collect(), x_max: x_max, markers: stop.clone(), tips: r_tips.clone(), bands: bands.clone())
                        }
                        <div class="rows">
                            <div class="r"><span class="l">"Bloom"</span>
                                <span>(facts.bloom.map(|(secs, w)| format!("{} g · {secs} s", grams(w))).unwrap_or_else(|| "–".into()))</span>
                            </div>
                            <div class="r"><span class="l">"Pours"</span><span>(if facts.pours.is_empty() { "–".to_owned() } else { facts.pours.len().to_string() })</span></div>
                            <div class="r"><span class="l">"Drawdown"</span><span>(facts.drawdown_ds.map(clock).unwrap_or_else(|| "–".into()))</span></div>
                            <div class="r"><span class="l">"Mean pour rate"</span><span>(fmt_rate(facts.pour_rate))</span></div>
                            <div class="r"><span class="l">"Peak pour rate"</span><span>(fmt_rate(facts.peak_rate))</span></div>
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
    }
    .boxed())
}

#[derive(serde::Deserialize)]
pub struct RatingForm {
    #[serde(default)]
    rating: String,
}

/// The quick rating on a brew's page, shot or filter: 1–5, 0 clears.
#[route(POST "./rating")]
pub async fn rate(cx: &Cx, Form(f): Form<RatingForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = brew_id(cx)?.clone();
    let here = format!("/brews/{id}");
    let Ok(r) = f.rating.trim().parse::<i64>() else {
        return Ok(back(&here, "error", "Pick a rating from 1 to 5"));
    };
    let rating = (r > 0).then_some(r);
    let edit = pull_store::BrewEdit { rating: Some(rating), ..Default::default() };
    let p = pull(cx);
    let saved = if p.brew(&id).await?.is_shot() { p.edit_shot(&id, &edit, None).await } else { p.edit_filter_brew(&id, &edit, None).await };
    match saved {
        Ok(_) => Ok(back(&here, "saved", if rating.is_some() { "Rated" } else { "Rating cleared" })),
        Err(e) => Ok(back(&here, "error", &user_error(e)?)),
    }
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let id = brew_id(cx)?;
    if p.brew(id).await?.is_shot() {
        let t = p.delete_shot_undoable(id).await?;
        return Ok(crate::ui::undoable("/brews?mode=espresso", &t));
    }
    let t = p.delete_filter_brew_undoable(id).await?;
    Ok(crate::ui::undoable("/brews?mode=filter", &t))
}
