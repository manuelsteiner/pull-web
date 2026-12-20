//! Stats across every bag: how much, how good, when, and which beans.
//! The bean page has the per-bag dial-in; this is the long view.

use pull_service::{Overview, Summary};
use topcoat::{
    Result,
    context::Cx,
    router::{page, query_params},
    view::{View, view},
};

use crate::ui::{DROP_OUTLINE, drop_icon, file_url, guard, icon, pull};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct StatsQuery {
    pub range: Option<String>,
}

const RANGES: [(&str, &str, Option<i64>); 4] = [("30", "30 days", Some(30)), ("90", "90 days", Some(90)), ("365", "Year", Some(365)), ("all", "All", None)];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "9 Dec" (the year when it isn't this one), seen from the overview's last day.
fn short_day(o: &Overview, day: i64) -> String {
    crate::dates::plain_day(day, o.to_day)
}

fn month_year(day: i64) -> String {
    let (y, m, _) = pull_domain::rules::civil_from_days(day);
    format!("{} {y}", MONTHS[(m - 1) as usize])
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// One column: height in percent of the plot, its tooltip, and the x label
/// under it (empty for most, so labels don't crowd).
#[derive(Clone)]
pub struct Bar {
    h: f64,
    tip: String,
    label: String,
    current: bool,
}

/// About three gridlines on a 1 / 2 / 5 step from zero up past `max`.
fn count_ticks(max: f64) -> (f64, Vec<f64>) {
    let raw = (max / 3.0).max(1.0);
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10.0 * mag);
    let top = ((max / step).ceil() * step).max(step);
    let ticks = (0..=((top / step).round() as i64)).map(|i| i as f64 * step).collect();
    (top, ticks)
}

/// Columns from a zero baseline. One series: no legend; the title names it
/// and every column has a tooltip.
#[topcoat::view::component]
async fn bars(cx: &Cx, title: &'static str, sub: String, aria: String, bars: Vec<Bar>, top: f64, ticks: Vec<f64>, fmt_tick: fn(f64) -> String) -> Result<impl View> {
    let n = bars.len().max(1);
    let y = move |v: f64| 100.0 * (1.0 - v / top);
    Ok(view! {
        <figure class="chart bars" role="img" aria-label=(aria)>
            <figcaption><span class="chart-title">(title)</span>" " <span class="dim">(&sub)</span></figcaption>
            <div class="plot">
                <div class="yaxis" aria-hidden="true">
                    for t in &ticks { <span style=(format!("top:{:.2}%", y(*t)))>(fmt_tick(*t))</span> }
                </div>
                <div class="area">
                    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                        for t in &ticks { <line class=(if *t == 0.0 { "grid base" } else { "grid" }) x1="0" x2="100" y1=(y(*t)) y2=(y(*t))></line> }
                    </svg>
                    <div class="cols">
                        for b in &bars {
                            <span class=(if b.current { "col current" } else { "col" }) tabindex="0" data-tip=(&b.tip) aria-label=(&b.tip)>
                                <span class="bar" style=(format!("height:{:.2}%", b.h))></span>
                            </span>
                        }
                    </div>
                </div>
            </div>
            <div class="xaxis ticks" aria-hidden="true">
                for (i, b) in bars.iter().enumerate() {
                    if !b.label.is_empty() { <span style=(format!("left:{:.2}%", 100.0 * (i as f64 + 0.5) / n as f64))>(&b.label)</span> }
                }
            </div>
        </figure>
    })
}

fn every(n: usize, want: usize) -> usize {
    n.div_ceil(want.max(1)).max(1)
}

fn period_bars(o: &Overview) -> (Vec<Bar>, f64, Vec<f64>) {
    count_bars(o, &o.periods, o.monthly, ("shot", "shots"))
}

/// Shots or brews per week (month), the newest last.
fn count_bars(o: &Overview, periods: &[pull_service::Period], monthly: bool, noun: (&str, &str)) -> (Vec<Bar>, f64, Vec<f64>) {
    let max = periods.iter().map(|p| p.shots).max().unwrap_or(0) as f64;
    let (top, ticks) = count_ticks(max);
    let n = periods.len();
    let k = every(n, 6);
    let bars = periods
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let count = plural(p.shots, noun.0, noun.1);
            Bar {
                h: 100.0 * p.shots as f64 / top,
                tip: if monthly { format!("{}: {count}", month_year(p.start_day)) } else { format!("Week of {}: {count}", short_day(o, p.start_day)) },
                // Label from the newest backwards so this week always has one.
                label: if (n - 1 - i).is_multiple_of(k) { if monthly { MONTHS[(pull_domain::rules::civil_from_days(p.start_day).1 - 1) as usize].to_string() } else { short_day(o, p.start_day) } } else { String::new() },
                current: i + 1 == n,
            }
        })
        .collect();
    (bars, top, ticks)
}

fn hour_bars(o: &Overview) -> (Vec<Bar>, f64, Vec<f64>) {
    hours_of(&o.hours, ("shot", "shots"))
}

/// Shots or brews by hour of day.
fn hours_of(hours: &[usize; 24], noun: (&str, &str)) -> (Vec<Bar>, f64, Vec<f64>) {
    let max = hours.iter().copied().max().unwrap_or(0) as f64;
    let (top, ticks) = count_ticks(max);
    let bars = hours
        .iter()
        .enumerate()
        .map(|(h, c)| Bar {
            h: 100.0 * *c as f64 / top,
            tip: format!("{h:02}:00–{:02}:00: {}", (h + 1) % 24, plural(*c, noun.0, noun.1)),
            label: if h.is_multiple_of(6) { format!("{h:02}") } else { String::new() },
            current: false,
        })
        .collect();
    (bars, top, ticks)
}

fn age_label(from: i64, to: Option<i64>) -> String {
    match to {
        Some(t) => format!("{from}–{t}"),
        None => format!("{from}+"),
    }
}

fn int_tick(v: f64) -> String {
    format!("{v:.0}")
}

fn fmt_time(s: &Summary) -> String {
    s.time_s.map(|t| format!("{t:.1}")).unwrap_or_else(|| "–".into())
}

fn fmt_ratio(s: &Summary) -> String {
    s.ratio.map(|r| format!("1:{r:.1}")).unwrap_or_else(|| "–".into())
}

fn fmt_rating(s: &Summary) -> String {
    s.rating.map(|r| format!("{r:.1}")).unwrap_or_else(|| "–".into())
}

/// Grams, or kilograms past one.
fn fmt_coffee(g: f64) -> (String, &'static str) {
    if g >= 1000.0 { (format!("{:.2}", g / 1000.0), "kg") } else { (format!("{g:.0}"), "g") }
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let q = query_params::<StatsQuery>(cx)?.clone();
    let key = q.range.filter(|r| RANGES.iter().any(|(k, _, _)| k == r)).unwrap_or_else(|| "90".into());
    let days = RANGES.iter().find(|(k, _, _)| *k == key).and_then(|(_, _, d)| *d);
    let tz = p.local_tz().await;
    let o = p.overview(days, &tz).await?;
    let f = p.brew_overview(days, &tz).await?;
    let fs = f.summary.clone();
    let max_brewer = f.brewers.first().map(|b| b.summary.brews).unwrap_or(1).max(1);
    let max_recipe = f.recipes.first().map(|b| b.summary.brews).unwrap_or(1).max(1);
    let max_fbean = f.beans.first().map(|b| b.summary.brews).unwrap_or(1).max(1);
    let (fcoffee, fcoffee_unit) = fmt_coffee(fs.coffee_g);
    let s = o.summary.clone();
    let span_days = (o.to_day - o.from_day + 1).max(1);
    let per_week = s.shots as f64 * 7.0 / span_days as f64;
    let (coffee, coffee_unit) = fmt_coffee(o.coffee_g);
    let (pbars, ptop, pticks) = period_bars(&o);
    let (hbars, htop, hticks) = hour_bars(&o);
    let (fpbars, fptop, fpticks) = count_bars(&o, &f.periods, f.monthly, ("brew", "brews"));
    let (fhbars, fhtop, fhticks) = hours_of(&f.hours, ("brew", "brews"));
    let fpeak_hour = f.hours.iter().enumerate().max_by_key(|(_, c)| **c).map(|(h, _)| h).unwrap_or(0);
    let fperiod_aria = format!("Brews per {}", if f.monthly { "month" } else { "week" });
    let rated_ages: Vec<pull_service::AgeBucket> = o.ages.iter().filter(|a| a.summary.rating.is_some()).cloned().collect();
    let best_age = rated_ages.iter().filter(|a| a.summary.rated >= 2).max_by(|a, b| a.summary.rating.partial_cmp(&b.summary.rating).unwrap_or(std::cmp::Ordering::Equal)).cloned();
    let abars: Vec<Bar> = rated_ages
        .iter()
        .map(|a| Bar {
            h: 100.0 * a.summary.rating.unwrap_or(0.0) / 5.0,
            tip: format!("{} days off roast: {} over {}", age_label(a.from, a.to), fmt_rating(&a.summary), plural(a.summary.rated, "rated shot", "rated shots")),
            label: age_label(a.from, a.to),
            current: best_age.as_ref().is_some_and(|b| b.from == a.from),
        })
        .collect();
    let peak_hour = o.hours.iter().enumerate().max_by_key(|(_, c)| **c).map(|(h, _)| h).unwrap_or(0);
    let range_label = RANGES.iter().find(|(k, _, _)| *k == key).map(|(_, l, _)| *l).unwrap_or("");
    let period_aria = format!("Shots per {}, {} to {}", if o.monthly { "month" } else { "week" }, short_day(&o, o.from_day), short_day(&o, o.to_day));
    let beans = o.beans.clone();
    let flow_ages: Vec<pull_service::AgeBucket> = o.ages.iter().filter(|a| a.flow.curves > 0).cloned().collect();
    let max_bean = beans.first().map(|b| b.summary.shots).unwrap_or(1).max(1);
    Ok(view! {
        <main id="main">
            <div class="page-head">
                <h1>"Stats"</h1>
                <nav class="seg range" aria-label="Range">
                    for (k, label, _) in RANGES {
                        <a href=(format!("/stats?range={k}")) aria-current=((k == key).then_some("page"))>(label)</a>
                    }
                </nav>
            </div>
            if s.shots == 0 {
                <div class="empty">
                    drop_icon(class: "drop faint")
                    <p>"No shots in the last " (range_label.to_lowercase()) "."</p>
                    <a class="pill" href="/stats?range=all">icon(name: "down") "Show all"</a>
                </div>
            } else {
                <div class="kpis">
                    <div class="kpi">
                        <span class="label">"Shots"</span>
                        <span class="num-unit mid"><span class="n">(s.shots)</span></span>
                        <span class="secondary">(format!("{per_week:.1}")) " a week · " (plural(o.days_with_shots, "day", "days"))</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Rating"</span>
                        <span class="num-unit mid"><span class="n">(fmt_rating(&s))</span>if s.rating.is_some() { <span class="unit">"/5"</span> }</span>
                        <span class="secondary">(plural(s.rated, "shot", "shots")) " rated"</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Ratio"</span>
                        <span class="num-unit mid"><span class="n">(fmt_ratio(&s))</span></span>
                        <span class="secondary">"Mean, in to out"</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Time"</span>
                        <span class="num-unit mid"><span class="n">(fmt_time(&s))</span><span class="unit">"s"</span></span>
                        <span class="secondary">"Mean shot time"</span>
                    </div>
                    if o.flow.curves > 0 {
                        <div class="kpi">
                            <span class="label">"Flow"</span>
                            <span class="num-unit mid"><span class="n">(o.flow.mean_flow.map(|f| format!("{f:.1}")).unwrap_or_else(|| "–".into()))</span><span class="unit">"g/s"</span></span>
                            <span class="secondary">"First drops " (o.flow.first_drops_s.map(|f| format!("{f:.1} s")).unwrap_or_else(|| "–".into())) ", then " (o.flow.drops_to_stop_s.map(|f| format!("{f:.1} s")).unwrap_or_else(|| "–".into())) " to stop"</span>
                        </div>
                    }
                    <div class="kpi">
                        <span class="label">"Coffee"</span>
                        <span class="num-unit mid"><span class="n">(&coffee)</span><span class="unit">(coffee_unit)</span></span>
                        <span class="secondary">"Ground, all doses"</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Bags"</span>
                        <span class="num-unit mid"><span class="n">(beans.iter().filter(|b| b.bean.is_some()).count())</span></span>
                        <span class="secondary">"With shots"</span>
                    </div>
                </div>

                <section class="card">
                    bars(title: if o.monthly { "Shots per month" } else { "Shots per week" }, sub: String::new(), aria: period_aria, bars: pbars, top: ptop, ticks: pticks, fmt_tick: int_tick)
                </section>

                <div class="stats-two">
                    <section class="card">
                        bars(title: "When you pull", sub: format!("most around {peak_hour:02}:00"), aria: format!("Shots by hour of day, most around {peak_hour:02}:00"), bars: hbars, top: htop, ticks: hticks, fmt_tick: int_tick)
                    </section>
                    <section class="card">
                        if abars.len() >= 2 {
                            bars(
                                title: "Rating by bean age",
                                sub: best_age.as_ref().map(|b| format!("best at {} days off roast", age_label(b.from, b.to))).unwrap_or_else(|| "days off roast".into()),
                                aria: format!("Mean rating by days off roast, {} groups", abars.len()),
                                bars: abars,
                                top: 5.0,
                                ticks: vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0],
                                fmt_tick: int_tick
                            )
                        } else {
                            <figure class="chart">
                                <figcaption><span class="chart-title">"Rating by bean age"</span></figcaption>
                                <p class="secondary">"Rate shots from bags with a roast date, and this shows when the beans taste best."</p>
                            </figure>
                        }
                    </section>
                </div>

                if flow_ages.len() >= 2 {
                    <section class="card">
                        <div class="table-scroll"><table class="stat-table flush">
                            <caption><span class="chart-title">"Flow by bean age"</span>" " <span class="dim">"from " (plural(o.flow.curves, "weight curve", "weight curves"))</span></caption>
                            <thead><tr><th scope="col">"Days off roast"</th><th scope="col">"Curves"</th><th scope="col">"First drops"</th><th scope="col">"Drops to stop"</th><th scope="col">"Mean flow"</th><th scope="col">"Peak flow"</th></tr></thead>
                            <tbody>
                                for a in &flow_ages {
                                    <tr>
                                        <th scope="row">(age_label(a.from, a.to))</th>
                                        <td>(a.flow.curves)</td>
                                        <td>(a.flow.first_drops_s.map(|f| format!("{f:.1} s")).unwrap_or_else(|| "–".into()))</td>
                                        <td>(a.flow.drops_to_stop_s.map(|f| format!("{f:.1} s")).unwrap_or_else(|| "–".into()))</td>
                                        <td>(a.flow.mean_flow.map(|f| format!("{f:.1} g/s")).unwrap_or_else(|| "–".into()))</td>
                                        <td>(a.flow.peak_flow.map(|f| format!("{f:.1} g/s")).unwrap_or_else(|| "–".into()))</td>
                                    </tr>
                                }
                            </tbody>
                        </table></div>
                    </section>
                }

                <section class="card">
                    <div class="section-head"><h2>"Beans"</h2><span class="secondary">"Most shots first"</span></div>
                    <ul class="list bean-stats">
                        for b in &beans {
                            <li>
                                if let Some(bean) = &b.bean {
                                    <a href=(format!("/beans/{}", bean.row.id))>
                                        <span class="thumb">
                                            if let (Some(id), Some(sha)) = (&bean.cutout_id, &bean.cutout_sha) {
                                                <img class="cutout" src=(file_url(id, sha, "hub")) alt="" loading="lazy">
                                            } else if let (Some(id), Some(sha)) = (&bean.cover_id, &bean.cover_sha) {
                                                <img class="photo" src=(file_url(id, sha, "thumb")) alt="" loading="lazy">
                                            } else {
                                                drop_icon(class: "drop faint")
                                            }
                                        </span>
                                        bean_line(line: b.clone(), max: max_bean)
                                        icon(name: "next")
                                    </a>
                                } else {
                                    <a href="/brews?mode=espresso">
                                        <span class="thumb">drop_icon(class: "drop faint")</span>
                                        bean_line(line: b.clone(), max: max_bean)
                                        icon(name: "next")
                                    </a>
                                }
                            </li>
                        }
                    </ul>
                </section>
            }

            if fs.brews > 0 {
                <h2 class="group">"Filter brews"</h2>
                <div class="kpis">
                    <div class="kpi">
                        <span class="label">"Brews"</span>
                        <span class="num-unit mid"><span class="n">(fs.brews)</span></span>
                        <span class="secondary">(format!("{:.1}", fs.brews as f64 * 7.0 / ((o.to_day - o.from_day + 1).max(1)) as f64)) " a week"</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Rating"</span>
                        <span class="num-unit mid"><span class="n">(fs.rating.map(|r| format!("{r:.1}")).unwrap_or_else(|| "–".into()))</span>if fs.rating.is_some() { <span class="unit">"/5"</span> }</span>
                        <span class="secondary">(plural(fs.rated, "brew", "brews")) " rated"</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Ratio"</span>
                        <span class="num-unit mid"><span class="n">(fs.ratio.map(|r| format!("1:{r:.1}")).unwrap_or_else(|| "–".into()))</span></span>
                        <span class="secondary">"Mean, coffee to water"</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Time"</span>
                        <span class="num-unit mid"><span class="n">(fs.time_ds.map(pull_domain::brew::clock).unwrap_or_else(|| "–".into()))</span></span>
                        <span class="secondary">"Mean brew time"</span>
                    </div>
                    <div class="kpi">
                        <span class="label">"Coffee"</span>
                        <span class="num-unit mid"><span class="n">(&fcoffee)</span><span class="unit">(fcoffee_unit)</span></span>
                        <span class="secondary">(format!("{:.1}", fs.water_g / 1000.0)) " l of water"</span>
                    </div>
                </div>
                <section class="card">
                    bars(title: if f.monthly { "Brews per month" } else { "Brews per week" }, sub: String::new(), aria: fperiod_aria, bars: fpbars, top: fptop, ticks: fpticks, fmt_tick: int_tick)
                </section>
                <div class="stats-two">
                    <section class="card">
                        bars(title: "When you brew", sub: format!("most around {fpeak_hour:02}:00"), aria: format!("Brews by hour of day, most around {fpeak_hour:02}:00"), bars: fhbars, top: fhtop, ticks: fhticks, fmt_tick: int_tick)
                    </section>
                    <section class="card">
                        <div class="section-head"><h2>"Beans"</h2><span class="secondary">"Most brews first"</span></div>
                        if f.beans.is_empty() {
                            <p class="secondary">"Brews with a bag show up here."</p>
                        } else {
                            <ul class="list bean-stats">
                                for g in &f.beans {
                                    <li><a href=(format!("/beans/{}", g.id.clone().unwrap_or_default()))>
                                        gear_line(line: g.clone(), max: max_fbean)
                                        icon(name: "next")
                                    </a></li>
                                }
                            </ul>
                        }
                    </section>
                </div>
                <div class="stats-two">
                    <section class="card">
                        <div class="section-head"><h2>"Brewers"</h2><span class="secondary">"Most brews first"</span></div>
                        if f.brewers.is_empty() {
                            <p class="secondary">"Pick a brewer on your brews to see them here."</p>
                        } else {
                            <ul class="list bean-stats">
                                for g in &f.brewers {
                                    <li><a href=(format!("/brews?mode=filter&brewer={}", g.id.clone().unwrap_or_default()))>
                                        gear_line(line: g.clone(), max: max_brewer)
                                        icon(name: "next")
                                    </a></li>
                                }
                            </ul>
                        }
                    </section>
                    <section class="card">
                        <div class="section-head"><h2>"Recipes"</h2><span class="secondary">"Most brews first"</span></div>
                        if f.recipes.is_empty() {
                            <p class="secondary">"Brews with a recipe show up here."</p>
                        } else {
                            <ul class="list bean-stats">
                                for g in &f.recipes {
                                    <li><a href="/settings/recipes">
                                        gear_line(line: g.clone(), max: max_recipe)
                                        icon(name: "next")
                                    </a></li>
                                }
                            </ul>
                        }
                    </section>
                </div>
            }
        </main>
    })
}

/// A brewer or recipe: brews, ratio and time, a share bar, the rating.
#[topcoat::view::component]
async fn gear_line(cx: &Cx, line: pull_service::GearLine, max: usize) -> Result<impl View> {
    let s = line.summary.clone();
    Ok(view! {
        <span class="what">
            <span>(&line.name)</span>
            <span class="secondary">
                (plural(s.brews, "brew", "brews"))
                if let Some(r) = s.ratio { " · 1:" (format!("{r:.1}")) }
                if let Some(t) = s.time_ds { " · " (pull_domain::brew::clock(t)) }
            </span>
            <span class="share" aria-hidden="true"><span style=(format!("width:{:.1}%", 100.0 * s.brews as f64 / max as f64))></span></span>
        </span>
        if let Some(r) = s.rating {
            <span class="score" aria-label=(format!("Rated {r:.1} of 5"))>
                <svg viewBox="0 0 64 72" aria-hidden="true"><path d=(DROP_OUTLINE)></path></svg>
                (format!("{r:.1}"))
            </span>
        }
    })
}

#[topcoat::view::component]
async fn bean_line(cx: &Cx, line: pull_service::BeanLine, max: usize) -> Result<impl View> {
    let s = line.summary.clone();
    let roaster = line.bean.as_ref().and_then(|b| b.roaster_name.clone());
    Ok(view! {
        <span class="what">
            <span>(&line.name)</span>
            <span class="secondary">
                if let Some(r) = &roaster { (r) " · " }
                (plural(s.shots, "shot", "shots"))
                if s.ratio.is_some() { " · " (fmt_ratio(&s)) }
                if s.time_s.is_some() { " · " (fmt_time(&s)) " s" }
            </span>
            <span class="share" aria-hidden="true"><span style=(format!("width:{:.1}%", 100.0 * s.shots as f64 / max as f64))></span></span>
        </span>
        if let Some(r) = s.rating {
            <span class="score" aria-label=(format!("Rated {r:.1} of 5"))>
                <svg viewBox="0 0 64 72" aria-hidden="true"><path d=(DROP_OUTLINE)></path></svg>
                (format!("{r:.1}"))
            </span>
        }
    })
}
