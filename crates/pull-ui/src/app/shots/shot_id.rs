//! One shot, to look at. Editing is on `./edit`.

pub mod edit;

use topcoat::{
    Result,
    context::Cx,
    router::{error::{SeeOther, see_other}, module_param, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::Msg,
    ui::{drops, file_url, guard, hm, icon, notices, pull, ratio, tenths},
};

module_param!(pub shot_id: String else bad_request);

pub fn source_label(s: Option<&str>) -> &'static str {
    match s {
        Some("paddle") => "Paddle",
        Some("hub") => "Hub",
        Some("phone") => "Phone",
        _ => "Hub or paddle",
    }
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
    let today = tz.day(pull_service::now());
    let when = format!("{}, {}", crate::ui::day_label(tz.day(s.when()), today), hm(&tz, s.when()));
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/shots">icon(name: "back") "Shots"</a>
            <div class="page-head">
                <span class="tag">(&when)</span>
                <div class="head-actions">
                    <a class="pill" href=(format!("/shots/{id}/edit"))>icon(name: "edit") <span class="lbl">"Edit"</span></a>
                </div>
            </div>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class="shot-detail">
                <div class="head">
                    <span class="num-unit big" aria-label=(format!("{} seconds", tenths(s.duration_ds)))><span class="n">(tenths(s.duration_ds))</span><span class="unit">"s"</span></span>
                    <span class="secondary lead">
                        if let Some(y) = s.yield_dg { (tenths(y)) " g" } else { "Yield unknown" }
                        if let Some(t) = s.target_g { " out of " (t) " g" }
                    </span>
                    if s.rating.is_some() { <div class="big-drops">drops(rating: s.rating)</div> }
                </div>
                if let Some(b) = &bean {
                    <a class="card bean-mini link" href=(format!("/beans/{}", b.row.id))>
                        <div class="t">
                            if let (Some(cid), Some(sha)) = (&b.cutout_id, &b.cutout_sha) { <img src=(file_url(cid, sha, "hub")) alt=""> }
                            else if let (Some(cid), Some(sha)) = (&b.cover_id, &b.cover_sha) { <img src=(file_url(cid, sha, "thumb")) alt=""> }
                        </div>
                        <div class="grow">
                            <div class="name">(&b.row.name)</div>
                            <div class="secondary">(b.roaster_name.clone().unwrap_or_default()) if b.roaster_name.is_some() && !b.row.origin.is_empty() { " · " } (&b.row.origin)</div>
                        </div>
                        icon(name: "next")
                    </a>
                }
                <div class="card rows">
                    <div class="r"><span class="l">"Dose"</span><span>(s.dose_dg.map(|d| format!("{} g", tenths(d))).unwrap_or_else(|| "–".into()))</span></div>
                    <div class="r"><span class="l">"Grind"</span><span>(if s.grind.is_empty() { "–".to_owned() } else { s.grind.clone() })</span></div>
                    <div class="r"><span class="l">"Ratio"</span><span>(ratio(s.yield_dg, s.dose_dg).unwrap_or_else(|| "–".into()))</span></div>
                    if s.source.is_none() && s.device_id.is_none() {
                        <div class="r"><span class="l">"Added"</span><span>"By hand, on the web"</span></div>
                    } else {
                        <div class="r"><span class="l">"Started on"</span><span>(source_label(s.source.as_deref()))</span></div>
                        <div class="r"><span class="l">"Ended"</span><span>(match s.ended.as_deref() { Some("manual") => "By hand", Some("auto") => "Automatic", _ => "–" })</span></div>
                        <div class="r"><span class="l">"Saved by"</span><span>(s.device_name.clone().unwrap_or_else(|| "Web".into()))</span></div>
                    }
                </div>
                if !s.note.is_empty() {
                    <div class="card"><span class="label">"Note"</span><p class="note">(&s.note)</p></div>
                }
            </div>
        </main>
    })
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).delete_shot(shot_id(cx)?, false, None).await?;
    Ok(see_other("/shots?saved=Shot+deleted"))
}
