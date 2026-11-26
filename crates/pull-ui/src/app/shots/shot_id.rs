//! One shot: the time as the big number, and the fields to edit.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, module_param, page, query_params, route,
    },
    view::{View, view},
};

use crate::{
    app::{Msg, beans::parse_tenths},
    ui::{DROP_OUTLINE, back, file_url, guard, hm, notices, pull, ratio, tenths, user_error},
};

module_param!(pub shot_id: String else bad_request);

fn source_label(s: Option<&str>) -> &'static str {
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
    let beans = p.beans(None).await?;
    let bean = match &s.bean_id {
        Some(b) => p.bean(b).await.ok(),
        None => None,
    };
    let msg = query_params::<Msg>(cx)?.clone();
    let today = tz.day(pull_service::now());
    let when = format!("{}, {}", crate::ui::day_label(tz.day(s.when()), today), hm(&tz, s.when()));
    let rating = s.rating.unwrap_or(0);
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/shots">"‹ Shots"</a>
            notices(saved: msg.saved.clone(), error: msg.error.clone())
            <div class="shot-detail">
                <div class="head">
                    <span class="tag">(&when)</span>
                    <span class="num-unit big" aria-label=(format!("{} seconds", tenths(s.duration_ds)))><span class="n">(tenths(s.duration_ds))</span><span class="unit">"s"</span></span>
                    <span class="secondary" style="font-size:1.0625rem">
                        if let Some(y) = s.yield_dg { (tenths(y)) " g" } else { "Yield unknown" }
                        if let Some(t) = s.target_g { " out of " (t) " g" }
                    </span>
                </div>
                <form class="card form" method="post" action=(href!(save, shot_id: id.clone()))>
                    if let Some(b) = &bean {
                        <div class="bean-mini">
                            <div class="t">
                                if let (Some(cid), Some(sha)) = (&b.cutout_id, &b.cutout_sha) { <img src=(file_url(cid, sha, "hub")) alt=""> }
                                else if let (Some(cid), Some(sha)) = (&b.cover_id, &b.cover_sha) { <img src=(file_url(cid, sha, "thumb")) alt=""> }
                            </div>
                            <div>
                                <div style="font-weight:500">(&b.row.name)</div>
                                <div class="secondary">(b.roaster_name.clone().unwrap_or_default()) if b.roaster_name.is_some() && !b.row.origin.is_empty() { " · " } (&b.row.origin)</div>
                            </div>
                        </div>
                    }
                    <div class="field">
                        <label for="bean_id">"Bean"</label>
                        <select id="bean_id" name="bean_id">
                            <option value="">"No bean"</option>
                            for b in &beans {
                                <option value=(&b.row.id) selected=(s.bean_id.as_deref() == Some(b.row.id.as_str()))>
                                    (&b.row.name) if let Some(r) = &b.roaster_name { " · " (r) } if b.row.archived_at.is_some() { " (finished)" }
                                </option>
                            }
                        </select>
                        <span class="help">"A correction keeps a grind or dose you typed."</span>
                    </div>
                    <div class="field-row">
                        <div class="field">
                            <label for="dose_g">"Dose"</label>
                            <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" value=(s.dose_dg.map(tenths).unwrap_or_default())><span class="u">"g in"</span></div>
                        </div>
                        <div class="field">
                            <label for="grind">"Grind"</label>
                            <input id="grind" name="grind" maxlength="40" value=(&s.grind) placeholder="2.5" autocomplete="off">
                        </div>
                    </div>
                    <div class="field">
                        <span class="label" id="rating-label">"Rating"</span>
                        <fieldset class="rating" role="radiogroup" aria-labelledby="rating-label" data-rating=(rating)>
                            <input type="radio" name="rating" value="0" id="r0" checked=(rating == 0) class="visually-hidden">
                            for i in 1..=5i64 {
                                <label class=(if i <= rating { "on" } else { "" }) for=(format!("r{i}"))>
                                    <input type="radio" name="rating" value=(i) id=(format!("r{i}")) checked=(rating == i) aria-label=(format!("{i} of 5"))>
                                    <svg viewBox="0 0 64 72" aria-hidden="true"><path d=(DROP_OUTLINE)></path></svg>
                                </label>
                            }
                        </fieldset>
                    </div>
                    <div class="field">
                        <label for="note">"Note"</label>
                        <textarea id="note" name="note" maxlength="2000">(&s.note)</textarea>
                    </div>
                    <div class="actions"><button class="pill main" type="submit">"Save"</button></div>
                </form>
                <div class="card rows">
                    <div class="r"><span class="l">"Ratio"</span><span>(ratio(s.yield_dg, s.dose_dg).unwrap_or_else(|| "–".into()))</span></div>
                    <div class="r"><span class="l">"Started on"</span><span>(source_label(s.source.as_deref()))</span></div>
                    <div class="r"><span class="l">"Ended"</span><span>(match s.ended.as_deref() { Some("manual") => "By hand", Some("auto") => "Automatic", _ => "–" })</span></div>
                    <div class="r"><span class="l">"Saved by"</span><span>(s.device_name.clone().unwrap_or_else(|| "Web".into()))</span></div>
                </div>
                <form method="post" action=(href!(delete, shot_id: id.clone())) data-confirm="Delete this shot?">
                    <button class="link-btn" type="submit">"Delete shot"</button>
                </form>
            </div>
        </main>
    })
}

#[derive(Deserialize)]
pub struct ShotForm {
    #[serde(default)]
    bean_id: String,
    #[serde(default)]
    dose_g: String,
    #[serde(default)]
    grind: String,
    #[serde(default)]
    rating: String,
    #[serde(default)]
    note: String,
}

#[route(POST "./save")]
pub async fn save(cx: &Cx, Form(f): Form<ShotForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let id = shot_id(cx)?.clone();
    let here = href!(page, shot_id: id.clone()).resolve(cx);
    let p = pull(cx);
    let cur = p.shot(&id).await?;
    let dose = match parse_tenths(&f.dose_g) {
        Ok(d) => d,
        Err(e) => return Ok(back(&here, "error", &e)),
    };
    let bean = (!f.bean_id.is_empty()).then(|| f.bean_id.clone());
    let rating = f.rating.parse::<i64>().ok().filter(|r| *r > 0);
    // Only what changed, so an untouched dose doesn't count as typed by hand.
    let edit = pull_store::BrewEdit {
        bean_id: (bean != cur.bean_id).then_some(bean),
        dose_dg: (dose != cur.dose_dg).then_some(dose),
        grind: (f.grind.trim() != cur.grind).then(|| f.grind.trim().to_owned()),
        rating: (rating != cur.rating).then_some(rating),
        note: (f.note != cur.note).then(|| f.note.clone()),
        yield_dg: None,
    };
    match p.edit_shot(&id, &edit, None).await {
        Ok(_) => Ok(back(&here, "saved", "Saved")),
        Err(e) => Ok(back(&here, "error", &user_error(e)?)),
    }
}

#[route(POST "./delete")]
pub async fn delete(cx: &Cx) -> Result<SeeOther> {
    guard(cx).await?;
    pull(cx).delete_shot(shot_id(cx)?, false, None).await?;
    Ok(see_other("/shots?saved=Shot+deleted"))
}
