//! Add a shot by hand: for a shot pulled without the hub, or one it missed.

use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{content::Form, error::{SeeOther, see_other}, href, page, query_params, route},
    view::{View, view},
};

use crate::{
    app::{Msg, beans::parse_tenths},
    ui::{DROP_OUTLINE, back, guard, icon, notices, pull, user_error},
};

#[query_params(error = bad_request)]
#[derive(Clone)]
pub struct NewQuery {
    pub bean: Option<String>,
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let p = pull(cx);
    let msg = query_params::<Msg>(cx)?.clone();
    let q = query_params::<NewQuery>(cx)?.clone();
    let tz = p.local_tz().await;
    let beans = p.beans(Some(false)).await?;
    // The bag asked for, else the one of the last shot, else the newest bag.
    let last = p.shots(&pull_store::ShotQuery { bean_id: None, before: None, limit: 1 }).await?.into_iter().next();
    let pick = q.bean.or_else(|| last.and_then(|s| s.bean_id)).or_else(|| beans.first().map(|b| b.row.id.clone()));
    let now = pull_service::now();
    let (y, m, d) = pull_domain::rules::civil_from_days(tz.day(now));
    let (h, min) = tz.hm(now);
    Ok(view! {
        <main id="main" class="narrow">
            <a class="back" href="/shots">icon(name: "back") "Shots"</a>
            <div class="page-head"><h1>"Add a shot"</h1></div>
            notices(saved: None, error: msg.error.clone())
            <form class="card form" method="post" action=(href!(create))>
                <div class="field">
                    <label for="bean_id">"Bean"</label>
                    <select class="pick" id="bean_id" name="bean_id" data-search="Search beans">
                        <option value="">"No bean"</option>
                        for b in &beans {
                            <option value=(&b.row.id) selected=(pick.as_deref() == Some(b.row.id.as_str())) data-secondary=(b.roaster_name.clone().unwrap_or_default())>(&b.row.name)</option>
                        }
                    </select>
                </div>
                <div class="field-row two">
                    <div class="field">
                        <label for="dose_g">"Dose"</label>
                        <div class="with-unit"><input id="dose_g" name="dose_g" inputmode="decimal" placeholder="18.0"><span class="u">"g in"</span></div>
                    </div>
                    <div class="field">
                        <label for="time_s">"Time"</label>
                        <div class="with-unit"><input id="time_s" name="time_s" inputmode="decimal" required="" placeholder="28"><span class="u">"s"</span></div>
                    </div>
                    <div class="field">
                        <label for="yield_g">"Yield"</label>
                        <div class="with-unit"><input id="yield_g" name="yield_g" inputmode="decimal" placeholder="36.0" autofocus=""><span class="u">"g"</span></div>
                    </div>
                    <div class="field">
                        <label for="grind">"Grind"</label>
                        <input id="grind" name="grind" maxlength="40" placeholder="2.5" autocomplete="off">
                    </div>
                    <div class="field">
                        <label for="day">"Day"</label>
                        <input id="day" name="day" type="date" required="" value=(format!("{y:04}-{m:02}-{d:02}"))>
                    </div>
                    <div class="field">
                        <label for="at">"Time of day"</label>
                        <input id="at" name="at" type="time" required="" value=(format!("{h:02}:{min:02}"))>
                    </div>
                </div>
                <p class="help">"Empty dose and grind: the bag's dose and its last grind."</p>
                <div class="field">
                    <span class="label" id="rating-label">"Rating"</span>
                    <fieldset class="rating" role="radiogroup" aria-labelledby="rating-label" data-rating="0">
                        <input type="radio" name="rating" value="0" id="r0" checked="" class="visually-hidden">
                        for i in 1..=5i64 {
                            <label for=(format!("r{i}"))>
                                <input type="radio" name="rating" value=(i) id=(format!("r{i}")) aria-label=(format!("{i} of 5"))>
                                <svg viewBox="0 0 64 72" aria-hidden="true"><path d=(DROP_OUTLINE)></path></svg>
                            </label>
                        }
                    </fieldset>
                </div>
                <div class="field">
                    <label for="note">"Note"</label>
                    <textarea id="note" name="note" maxlength="2000" placeholder="Sour, a touch finer next time"></textarea>
                </div>
                <div class="actions"><button class="pill main" type="submit">"Add shot"</button><a class="pill" href="/shots">"Cancel"</a></div>
            </form>
        </main>
    })
}

#[derive(Deserialize)]
pub struct NewShotForm {
    #[serde(default)]
    bean_id: String,
    #[serde(default)]
    yield_g: String,
    #[serde(default)]
    time_s: String,
    #[serde(default)]
    dose_g: String,
    #[serde(default)]
    grind: String,
    #[serde(default)]
    day: String,
    #[serde(default)]
    at: String,
    #[serde(default)]
    rating: String,
    #[serde(default)]
    note: String,
}

/// "2026-11-26" + "08:14" in the owner's zone → Unix seconds.
fn local_to_unix(tz: &pull_domain::tz::Tz, day: &str, at: &str) -> Option<i64> {
    let mut d = day.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, dd) = (d.next()??, d.next()??, d.next()??);
    let (h, mi) = at.split_once(':')?;
    let (h, mi) = (h.parse::<i64>().ok()?, mi.get(..2)?.parse::<i64>().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&dd) || !(0..24).contains(&h) || !(0..60).contains(&mi) {
        return None;
    }
    let naive = pull_domain::rules::days_from_civil(y, m, dd) * 86400 + h * 3600 + mi * 60;
    let guess = naive - tz.offset_at(naive);
    Some(naive - tz.offset_at(guess))
}

#[route(POST)]
pub async fn create(cx: &Cx, Form(f): Form<NewShotForm>) -> Result<SeeOther> {
    guard(cx).await?;
    let p = pull(cx);
    let here = "/shots/new";
    let tz = p.local_tz().await;
    let parse = |v: &str| parse_tenths(v);
    let (yield_dg, time_ds, dose_dg) = match (parse(&f.yield_g), parse(&f.time_s), parse(&f.dose_g)) {
        (Ok(y), Ok(t), Ok(d)) => (y, t, d),
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return Ok(back(here, "error", &e)),
    };
    let Some(duration_ds) = time_ds else { return Ok(back(here, "error", "The time is missing.")) };
    let Some(started_at) = local_to_unix(&tz, &f.day, &f.at) else { return Ok(back(here, "error", "That day or time isn't valid.")) };
    let shot = pull_service::HandShot {
        bean_id: (!f.bean_id.is_empty()).then(|| f.bean_id.clone()),
        started_at,
        duration_ds,
        yield_dg,
        dose_dg,
        grind: Some(f.grind.trim().to_owned()),
        rating: f.rating.parse::<i64>().ok().filter(|r| *r > 0),
        note: f.note.clone(),
    };
    match p.add_shot_by_hand(shot).await {
        Ok(s) => Ok(see_other(format!("/shots/{}?saved=Shot+added", s.id))),
        Err(e) => Ok(back(here, "error", &user_error(e)?)),
    }
}
