//! Shot history, grouped by day, newest first.

pub mod shot_id;

use pull_store::ShotQuery;
use topcoat::{
    Result,
    context::Cx,
    router::{href, page, query_params},
    view::{View, view},
};

use crate::ui::{day_label, drop_icon, drops, guard, hm, opt_tenths, pull, ratio, tenths};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct Filter {
    pub bean: Option<String>,
    pub before: Option<String>,
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let f = query_params::<Filter>(cx)?.clone();
    let tz = p.local_tz().await;
    let before = f.before.as_deref().and_then(|c| c.split_once(':')).and_then(|(w, id)| Some((w.parse().ok()?, id.to_owned())));
    let shots = p.shots(&ShotQuery { bean_id: f.bean.clone(), before, limit: 100 }).await?;
    let bean = match &f.bean {
        Some(b) => p.bean(b).await.ok(),
        None => None,
    };
    let beans = p.beans(None).await?;
    let today = tz.day(pull_service::now());
    // Group by local day.
    let mut days: Vec<(i64, Vec<pull_store::Brew>)> = Vec::new();
    for s in &shots {
        let d = tz.day(s.when());
        match days.last_mut() {
            Some((day, list)) if *day == d => list.push(s.clone()),
            _ => days.push((d, vec![s.clone()])),
        }
    }
    let next = (shots.len() == 100).then(|| shots.last().map(|s| format!("{}:{}", s.when(), s.id))).flatten();
    Ok(view! {
        <main id="main">
            <div class="page-head">
                <h1>"Shots"</h1>
                <span class="grow"></span>
                <form method="get" action=(href!(page)) class="actions">
                    <label class="visually-hidden" for="bean-filter">"Bean"</label>
                    <select id="bean-filter" name="bean" onchange="this.form.submit()" style="height:40px;min-width:200px">
                        <option value="">"All beans"</option>
                        for b in &beans {
                            <option value=(&b.row.id) selected=(f.bean.as_deref() == Some(b.row.id.as_str()))>(&b.row.name) if let Some(r) = &b.roaster_name { " · " (r) }</option>
                        }
                    </select>
                    <noscript><button class="pill small" type="submit">"Filter"</button></noscript>
                </form>
            </div>
            if let Some(b) = &bean {
                <p class="secondary" style="margin:-16px 0 20px">"Only " (&b.row.name) ". " <a href=(href!(page))>"Show all"</a></p>
            }
            if shots.is_empty() {
                <div class="empty">
                    drop_icon(class: "drop faint")
                    <p>"No shots yet. Pull one on the hub."</p>
                </div>
            }
            <div id="shot-days">
            for (day, list) in &days {
                <section class="day" aria-labelledby=(format!("d{day}"))>
                    <h2 class="tag" id=(format!("d{day}"))>(day_label(*day, today))</h2>
                    <table class="shots">
                        <colgroup>
                            <col class="c-time"><col><col class="c-num"><col class="c-num"><col class="c-num mid"><col class="c-num wide"><col class="c-grind wide"><col class="c-rating">
                        </colgroup>
                        <thead class="visually-hidden">
                            <tr><th>"Time of day"</th><th>"Bean"</th><th class="num">"Time"</th><th class="num">"Yield"</th><th class="num mid">"Ratio"</th><th class="num wide">"Dose"</th><th class="wide">"Grind"</th><th>"Rating"</th></tr>
                        </thead>
                        <tbody>
                            for s in list {
                                <tr class="row" data-href=(href!(shot_id::page, shot_id: s.id.clone()))>
                                    <td class="num muted">(hm(&tz, s.when()))</td>
                                    <td class="bean-cell"><a href=(href!(shot_id::page, shot_id: s.id.clone()))>(s.bean_name.clone().unwrap_or_else(|| "No bean".into()))</a></td>
                                    <td class="num"><span class="num-unit">(tenths(s.duration_ds)) "\u{a0}s"</span></td>
                                    <td class="num">
                                        if s.yield_dg.is_some() { (opt_tenths(s.yield_dg)) "\u{a0}g" } else { <span class="dim">"–"</span> }
                                    </td>
                                    <td class="num mid muted">(ratio(s.yield_dg, s.dose_dg).unwrap_or_default())</td>
                                    <td class="num wide muted">if s.dose_dg.is_some() { (opt_tenths(s.dose_dg)) "\u{a0}g" }</td>
                                    <td class="wide">
                                        if s.grind.is_empty() { <span class="dim">"not set"</span> } else { (&s.grind) }
                                    </td>
                                    <td>drops(rating: s.rating)</td>
                                </tr>
                            }
                        </tbody>
                    </table>
                </section>
            }
            </div>
            if let Some(n) = &next {
                <p style="margin-top:28px"><a class="pill" href=(format!("?before={}{}", n, f.bean.as_ref().map(|b| format!("&bean={b}")).unwrap_or_default()))>"Older shots"</a></p>
            }
        </main>
    })
}
