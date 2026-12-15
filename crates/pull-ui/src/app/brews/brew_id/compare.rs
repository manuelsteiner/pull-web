//! Pick a shot to compare with: the same bean first, then recent ones.

pub mod other_id;

use topcoat::{
    Result,
    context::Cx,
    router::{page, query_params},
    view::{View, view},
};

use crate::app::brews::brew_id::brew_id as shot_id;
use crate::ui::{guard, icon, pull, tenths};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct CompareQuery {
    pub q: Option<String>,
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
    let today = tz.day(pull_service::now());
    let term = query_params::<CompareQuery>(cx)?.q.as_deref().unwrap_or("").trim().to_owned();
    let groups = if term.is_empty() {
        let same = match &s.bean_id {
            Some(b) => p.shots(&pull_store::ShotQuery { bean_id: Some(b.clone()), before: None, limit: 30 }).await?.into_iter().filter(|x| x.id != id).collect(),
            None => Vec::new(),
        };
        let recent = p.shots(&pull_store::ShotQuery { bean_id: None, before: None, limit: 30 }).await?.into_iter().filter(|x| x.id != id && x.bean_id != s.bean_id).take(15).collect();
        vec![("Same bean", same), ("Recent", recent)]
    } else {
        let day = crate::dates::parse_day(&term, today).map(|d| {
            tz.local_to_unix(d * 86400)..tz.local_to_unix((d + 1) * 86400)
        });
        vec![("Matches", p.search_comparison_shots(&id, &term, day).await?)]
    };
    let label = |x: &pull_store::Brew| crate::dates::Dated::at(&tz, x.when());
    let rows = |list: &[pull_store::Brew]| list.iter().map(|x| (x.id.clone(), label(x), format!("{} s", tenths(x.duration_ds)), x.bean_name.clone().unwrap_or_else(|| "No bean".into()))).collect::<Vec<_>>();
    let groups: Vec<_> = groups.into_iter().map(|(title, shots)| (title, rows(&shots))).collect();
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(format!("/brews/{id}"))>icon(name: "back") "Shot"</a>
            <div class="page-head"><h1>"Compare with"</h1></div>
            <form class="actions compare-search" data-compare-search="" method="get" action=(format!("/brews/{id}/compare"))>
                <label class="label" for="compare-q">"Find a shot"</label>
                <input id="compare-q" type="search" name="q" value=(&term) placeholder="Bean, roaster, note or day: 9 Dec" autocomplete="off">
                <button class="pill" type="submit">icon(name: "search") "Search"</button>
            </form>
            <div class="compare-results" data-compare-results="" role="region" aria-label="Comparison results" aria-live="polite" tabindex="0">
            if groups.iter().all(|(_, list)| list.is_empty()) {
                <p class="secondary">(if term.is_empty() { "There's no other shot yet." } else { "No matching shots." })</p>
            }
            for (title, list) in &groups {
                if !list.is_empty() {
                    <section class="card">
                        <div class="section-head"><h2>(title)</h2></div>
                        <ul class="list">
                            for (oid, when, time, bean) in list {
                                <li><a href=(format!("/brews/{id}/compare/{oid}"))>
                                    <span class="what"><span>crate::dates::when(d: when.clone())</span><span class="secondary">(bean) " · " (time)</span></span>
                                    icon(name: "next")
                                </a></li>
                            }
                        </ul>
                    </section>
                }
            }
            </div>
        </main>
    })
}
