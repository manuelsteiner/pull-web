//! Shared pieces: the guard, formatting, and small components.

use pull_domain::tz::Tz;
use pull_service::Pull;
use topcoat::{
    Result,
    context::{Cx, context},
    router::error::see_other,
    session,
    view::{View, component, view},
};

pub fn pull(cx: &Cx) -> &Pull {
    context::<Pull>(cx)
}

/// The hex form of the current session token's hash.
pub async fn session_hash(cx: &Cx) -> Result<Option<String>> {
    Ok(session::token_hash(cx).await?.map(|h| hex::encode(*h)))
}

/// Only the signed-in owner gets past this; everyone else is sent to sign in
/// (or to set up the owner on a fresh install).
pub async fn guard(cx: &Cx) -> Result<()> {
    let p = pull(cx);
    if !p.owner_exists().await? {
        return Err(see_other("/setup").into());
    }
    let ok = match session_hash(cx).await? {
        Some(h) => p.session_valid(&h).await?,
        None => false,
    };
    if !ok {
        return Err(see_other("/login").into());
    }
    Ok(())
}

/// Tenths as "36.2".
pub fn tenths(v: i64) -> String {
    format!("{}.{}", v / 10, v.rem_euclid(10))
}

pub fn opt_tenths(v: Option<i64>) -> String {
    v.map(tenths).unwrap_or_default()
}

/// "1:2.0".
pub fn ratio(yield_dg: Option<i64>, dose_dg: Option<i64>) -> Option<String> {
    match (yield_dg, dose_dg) {
        (Some(y), Some(d)) if d > 0 => Some(format!("1:{:.1}", y as f64 / d as f64)),
        _ => None,
    }
}

pub fn hm(tz: &Tz, t: i64) -> String {
    let (h, m) = tz.hm(t);
    format!("{h:02}:{m:02}")
}

const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "Today", "Yesterday", "Mon 23 Nov".
pub fn day_label(day: i64, today: i64) -> String {
    match today - day {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => {
            let (y, m, d) = pull_domain::rules::civil_from_days(day);
            let (ty, _, _) = pull_domain::rules::civil_from_days(today);
            let wd = WEEKDAYS[day.rem_euclid(7) as usize];
            if y == ty { format!("{wd} {d} {}", MONTHS[(m - 1) as usize]) } else { format!("{wd} {d} {} {y}", MONTHS[(m - 1) as usize]) }
        }
    }
}

pub fn days_off_roast(tz: &Tz, roast_date: &Option<String>) -> Option<i64> {
    let today = tz.day(pull_service::now());
    roast_date.as_deref().and_then(|d| pull_domain::rules::days_off_roast(d, today))
}

/// "16 days off roast · 6 shots left".
pub fn bag_meta(tz: &Tz, b: &pull_store::Bean) -> String {
    let mut parts = Vec::new();
    if let Some(d) = days_off_roast(tz, &b.row.roast_date) {
        parts.push(match d {
            0 => "roasted today".to_owned(),
            1 => "1 day off roast".to_owned(),
            d if d < 0 => "roast date ahead".to_owned(),
            d => format!("{d} days off roast"),
        });
    }
    if let Some(left) = pull_domain::rules::shots_left(b.row.bag_g, b.row.dose_dg, b.used_dg) {
        parts.push(if left == 1 { "1 shot left".into() } else { format!("{left} shots left") });
    } else if b.shots > 0 {
        parts.push(if b.shots == 1 { "1 shot".into() } else { format!("{} shots", b.shots) });
    }
    parts.join(" · ")
}

pub fn file_url(id: &str, sha: &str, variant: &str) -> String {
    format!("/files/{id}?variant={variant}&v={}", &sha[..12])
}

pub const DROP_OUTLINE: &str = "M32 6 C32 6 14 30 14 44 a18 18 0 0 0 36 0 C50 30 32 6 32 6 Z";
pub const DROP_CREMA: &str = "M24 46 a8 8 0 0 0 8 8";

/// The drop. `faint`: hairline outline only (empty states).
#[component]
pub async fn drop_icon(cx: &Cx, class: &'static str) -> Result<impl View> {
    Ok(view! {
        <svg class=(class) viewBox="0 0 64 72" aria-hidden="true">
            <path class="o" d=(DROP_OUTLINE)></path>
            <path class="c" d=(DROP_CREMA)></path>
        </svg>
    })
}

/// Five rating drops, read-only; nothing when not rated.
#[component]
pub async fn drops(cx: &Cx, rating: Option<i64>) -> Result<impl View> {
    Ok(view! {
        if let Some(r) = rating {
            <span class="drops" role="img" aria-label=(format!("{r} of 5"))>
                for i in 1..=5i64 {
                    <svg class=(if i <= r { "full" } else { "" }) viewBox="0 0 64 72" aria-hidden="true"><path d=(DROP_OUTLINE)></path></svg>
                }
            </span>
        }
    })
}

/// A green confirmation or an amber problem from `?saved=` / `?error=`.
#[component]
pub async fn notices(cx: &Cx, saved: Option<String>, error: Option<String>) -> Result<impl View> {
    Ok(view! {
        if let Some(e) = &error {
            <div class="notice amber" role="alert">(e)</div>
        }
        if let Some(s) = &saved {
            <div class="notice green rise" role="status">
                <svg class="check check-draw" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5 L6.5 12 L13 4.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"></path></svg>
                (s)
            </div>
        }
    })
}

/// A redirect back to `path` carrying a message for `notices`.
pub fn back(path: &str, key: &str, msg: &str) -> topcoat::router::error::SeeOther {
    let sep = if path.contains('?') { '&' } else { '?' };
    see_other(format!("{path}{sep}{key}={}", urlencoding::encode(msg)))
}

/// A service error as a message for the user (validation), or the error.
pub fn user_error(e: pull_service::Error) -> std::result::Result<String, pull_service::Error> {
    match e {
        pull_service::Error::Invalid(m) | pull_service::Error::Conflict(m) => Ok(m),
        pull_service::Error::Media(m) => Ok(m.to_string()),
        pull_service::Error::NotFound => Ok("Not found.".into()),
        other => Err(other),
    }
}

const EYE: &str = "M2.5 12 C5 7 8.3 5 12 5 S19 7 21.5 12 C19 17 15.7 19 12 19 S5 17 2.5 12 Z";

/// A password field with the hub setup page's eye toggle. The button stays
/// hidden until the script runs, so without JS it's a plain password field.
#[component]
pub async fn password_input(cx: &Cx, id: &'static str, autocomplete: &'static str, min: Option<u32>) -> Result<impl View> {
    Ok(view! {
        <div class="pw">
            <input id=(id) name=(id) type="password" autocomplete=(autocomplete) required="" minlength=(min) autocapitalize="none" spellcheck="false">
            <button type="button" class="eye" aria-controls=(id) aria-label="Show password" aria-pressed="false" hidden="">
                <svg class="open" viewBox="0 0 24 24" aria-hidden="true"><path d=(EYE)></path><circle cx="12" cy="12" r="3"></circle></svg>
                <svg class="off" viewBox="0 0 24 24" aria-hidden="true"><path d=(EYE)></path><circle cx="12" cy="12" r="3"></circle><path d="M4 4 L20 20"></path></svg>
            </button>
        </div>
    })
}
