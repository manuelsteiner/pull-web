//! Pick a shot to compare with: the same bean first, then recent ones.

pub mod other_id;

use topcoat::{
    Result,
    context::Cx,
    router::page,
    view::{View, view},
};

use super::shot_id;
use crate::ui::{guard, hm, icon, pull, tenths};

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
    let same: Vec<pull_store::Brew> = match &s.bean_id {
        Some(b) => p.shots(&pull_store::ShotQuery { bean_id: Some(b.clone()), before: None, limit: 30 }).await?.into_iter().filter(|x| x.id != id).collect(),
        None => Vec::new(),
    };
    let recent: Vec<pull_store::Brew> = p.shots(&pull_store::ShotQuery { bean_id: None, before: None, limit: 30 }).await?.into_iter().filter(|x| x.id != id && x.bean_id != s.bean_id).take(15).collect();
    let label = |x: &pull_store::Brew| format!("{}, {}", crate::ui::day_label(tz.day(x.when()), today), hm(&tz, x.when()));
    let rows = |list: &[pull_store::Brew]| list.iter().map(|x| (x.id.clone(), label(x), format!("{} s", tenths(x.duration_ds)), x.bean_name.clone().unwrap_or_else(|| "No bean".into()))).collect::<Vec<_>>();
    let (same_rows, recent_rows) = (rows(&same), rows(&recent));
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href=(format!("/shots/{id}"))>icon(name: "back") "Shot"</a>
            <div class="page-head"><h1>"Compare with"</h1></div>
            if same_rows.is_empty() && recent_rows.is_empty() { <p class="secondary">"There's no other shot yet."</p> }
            for (title, list) in [("Same bean", &same_rows), ("Recent", &recent_rows)] {
                if !list.is_empty() {
                    <section class="card">
                        <div class="section-head"><h2>(title)</h2></div>
                        <ul class="list">
                            for (oid, when, time, bean) in list {
                                <li><a href=(format!("/shots/{id}/compare/{oid}"))>
                                    <span class="what"><span>(when)</span><span class="secondary">(bean) " · " (time)</span></span>
                                    icon(name: "next")
                                </a></li>
                            }
                        </ul>
                    </section>
                }
            }
        </main>
    })
}
