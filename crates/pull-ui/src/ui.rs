//! Shared pieces: the guard, formatting, and small components.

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
        let uri = topcoat::router::request::uri(cx);
        let here = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
        return Err(see_other(if here == "/" { "/login".to_owned() } else { format!("/login?next={}", urlencoding::encode(here)) }).into());
    }
    Ok(())
}

/// The base URL the browser sees (`--public-url`, else the Host).
pub fn base_url(cx: &Cx) -> String {
    let host = topcoat::router::request::headers(cx).get("host").and_then(|v| v.to_str().ok());
    pull(cx).base_url(host)
}

/// Start a signed-in session (the cookie) and record it with its method.
pub async fn begin_session(cx: &Cx, method: &str) -> Result<()> {
    let s = session::start(cx).await?;
    let expires = s.expires_at.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let ua = topcoat::router::request::headers(cx).get("user-agent").and_then(|v| v.to_str().ok()).unwrap_or("").chars().take(200).collect::<String>();
    pull(cx).start_session_with(method, &hex::encode(*s.token_hash), expires, &ua).await?;
    Ok(())
}

/// A local path to return to after signing in (never another site).
pub fn safe_next(next: Option<&str>) -> Option<String> {
    next.filter(|n| n.starts_with('/') && !n.starts_with("//") && !n.starts_with("/\\")).map(str::to_owned)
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

/// "112 g left · about 6 shots or 7 brews" (or "8 shots · 3 brews" when the
/// bag size isn't known): the bean page's Status, where the days off roast
/// are already on the Roasted row.
pub fn bag_left(b: &pull_store::Bean) -> String {
    b.left_text()
}

/// Where a bag is in its espresso window and the dot for it, as the bean
/// page and the list say it: "In its window, 5 days left" (green), "Resting,
/// ready in 2 days" (amber), "Past its best" (grey), "Frozen". Once thawed,
/// "· 9 days frozen" follows. None without a roast date or a window.
pub fn rest_state(b: &pull_store::Bean, today: i64) -> Option<(String, &'static str)> {
    b.row.roast_date.as_deref().and_then(|d| pull_domain::rules::days_off_roast(d, today)).filter(|d| *d >= 0)?;
    let st = b.rest_at(today)?;
    let dot = match st {
        pull_domain::roast::Rest::Resting { .. } => "dot amber",
        pull_domain::roast::Rest::Window { .. } => "dot green",
        pull_domain::roast::Rest::Past { .. } => "dot grey",
        pull_domain::roast::Rest::Frozen => "dot frozen",
    };
    Some((st.label(), dot))
}

/// The bag page's rest timeline (the app's): where today sits between
/// roasting and the window. Positions are % of the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct RestBar {
    pub label: String,
    pub dot: &'static str,
    /// Days that count (off roast, minus freezer days).
    pub age: i64,
    pub from: i64,
    pub to: i64,
    pub window_left: f64,
    pub window_width: f64,
    pub today: f64,
    pub in_window: bool,
    pub frozen: bool,
}

impl RestBar {
    pub fn aria(&self) -> String {
        format!("Rest: {}. Day {} off roast, window {} to {} days.", self.label, self.age, self.from, self.to)
    }
}

/// None without a roast date (not in the future) or a window.
pub fn rest_bar(b: &pull_store::Bean, today: i64) -> Option<RestBar> {
    let (label, dot) = rest_state(b, today)?;
    let w = b.rest_window?;
    let roast = b.row.roast_date.as_deref().and_then(pull_domain::rules::parse_day)?;
    let age = pull_domain::roast::rest_age(roast, b.freeze(), today).max(0);
    Some(rest_bar_at(label, dot, age, w.from, w.to))
}

fn rest_bar_at(label: String, dot: &'static str, age: i64, from: i64, to: i64) -> RestBar {
    let (s, e, a) = (from as f64, to as f64, age as f64);
    let scale = (e + 3f64.max((e - s) / 2.0)).max((a + 1.0).min(e * 2.0)).max(1.0);
    let pct = |v: f64| (100.0 * v / scale).clamp(0.0, 100.0);
    RestBar {
        in_window: dot == "dot green",
        frozen: dot == "dot frozen",
        label,
        dot,
        age,
        from,
        to,
        window_left: pct(s),
        window_width: pct(e) - pct(s),
        today: pct(a),
    }
}

/// A list row's third line for a bag: the rest dot and label, or the
/// freeze note, else what little there is ("New bag", "Finished · 12 shots").
pub fn bean_status(b: &pull_store::Bean, today: i64) -> (String, Option<&'static str>) {
    // What the bag made: "12 shots", "3 brews" or "12 shots · 3 brews".
    let count = |n: i64, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let shots = || match (b.shots, b.brews) {
        (s, 0) => count(s, "shot", "shots"),
        (0, w) => count(w, "brew", "brews"),
        (s, w) => format!("{} · {}", count(s, "shot", "shots"), count(w, "brew", "brews")),
    };
    if b.row.archived_at.is_some() {
        return (if b.shots + b.brews > 0 { format!("Finished · {}", shots()) } else { "Finished".into() }, None);
    }
    if b.frozen(today) {
        return ("Frozen".into(), Some("dot frozen"));
    }
    let thawed = match b.frozen_days(today) {
        0 => String::new(),
        1 => " · 1 day frozen".into(),
        n => format!(" · {n} days frozen"),
    };
    match rest_state(b, today) {
        Some((label, dot)) => (format!("{label}{thawed}"), Some(dot)),
        None if !thawed.is_empty() => (thawed.trim_start_matches(" · ").to_owned(), Some("dot frozen")),
        None if b.shots + b.brews == 0 => ("New bag".into(), None),
        None => (shots(), None),
    }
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

pub const DRIPPER_OUTLINE: &str = "M10 12 H54 L40 40 H24 Z";
pub const DRIPPER_DROP: &str = "M32 47 C32 47 25.5 55.5 25.5 60 a6.5 6.5 0 0 0 13 0 C38.5 55.5 32 47 32 47 Z";

/// Brew mode's mark: the dripper, drawn like the drop, with a filled Straw
/// drop beneath it. `faint`: hairline only (empty states).
#[component]
pub async fn dripper_icon(cx: &Cx, class: &'static str) -> Result<impl View> {
    Ok(view! {
        <svg class=(class) viewBox="0 0 64 72" aria-hidden="true">
            <path class="o" d=(DRIPPER_OUTLINE)></path>
            <path class="c" d=(DRIPPER_DROP)></path>
        </svg>
    })
}

/// The small mark before a brew's figures in a list: the drop for a shot,
/// the dripper for a filter brew.
#[component]
pub async fn mode_glyph(cx: &Cx, shot: bool) -> Result<impl View> {
    Ok(view! {
        if shot {
            <svg class="mode-glyph drop" viewBox="0 0 64 72" aria-hidden="true"><path class="o" d=(DROP_OUTLINE)></path><path class="c" d=(DROP_CREMA)></path></svg>
        } else {
            <svg class="mode-glyph dripper" viewBox="0 0 64 72" aria-hidden="true"><path class="o" d=(DRIPPER_OUTLINE)></path><path class="c" d=(DRIPPER_DROP)></path></svg>
        }
    })
}

/// A drawing of a piece of gear (`pull_domain::pictures`).
/// Decorative: the name is always next to it.
#[component]
pub async fn picture(cx: &Cx, key: &'static str, class: &'static str) -> Result<impl View> {
    Ok(view! {
        <svg class=(format!("pic {class}")) viewBox="0 0 96 96" aria-hidden="true">(topcoat::view::Unescaped::new_unchecked(pull_domain::pictures::art(key)))</svg>
    })
}

/// The drawing by the title on an add or edit page, a button with a pencil
/// that opens the set: Automatic (what the name says) or one picked from
/// it, saved with the page's form (id "gear"). `from`: the ids of the inputs
/// that say what it is, `method` a brewer's; pull.js keeps the drawing and
/// Automatic current while they're typed.
#[component]
pub async fn picture_pick(cx: &Cx, kind: pull_domain::pictures::Kind, chosen: Option<String>, auto: &'static str, from: &'static str, #[default] method: Option<&'static str>) -> Result<impl View> {
    use pull_domain::pictures::{find, for_method, of, offered, shown};
    let now = chosen.as_deref().and_then(|k| find(kind, k));
    let auto_label = find(kind, auto).map(|p| p.label).unwrap_or_default();
    let methods: String = pull_domain::brew::Method::FILTER.iter().map(|m| format!("{}={}", m.as_str(), for_method(m.as_str()))).collect::<Vec<_>>().join(" ");
    // Shown by name; `rank` is the matching order, for ties.
    let all: Vec<(&'static pull_domain::pictures::Picture, usize)> = offered(kind).into_iter().map(|p| (p, of(kind).position(|q| q.key == p.key).unwrap_or(0))).collect();
    let plain = shown(kind, None, &[], None);
    let says = now.map_or_else(|| format!("Picture: Automatic, {auto_label}"), |p| format!("Picture: {}", p.label));
    Ok(view! {
        <details class="pic-pick" data-from=(from) data-method=(method.unwrap_or_default()) data-methods=(methods) data-plain=(plain)>
            <summary aria-label=(says) title="Change picture">
                picture(key: now.map_or(auto, |p| p.key), class: "head")
                <span class="pic-edit">icon(name: "edit")</span>
            </summary>
            <div class="pic-pop">
                <div class="pic-grid" role="radiogroup" aria-label="Picture">
                    <label class="pic-tile">
                        <input type="radio" name="picture" value="" form="gear" checked=(now.is_none())>
                        picture(key: auto, class: "") <span>"Automatic"</span> <small>(auto_label)</small>
                    </label>
                    for (p, rank) in all {
                        <label class="pic-tile" data-words=(p.words) data-rank=(rank)>
                            <input type="radio" name="picture" value=(p.key) form="gear" checked=(now.is_some_and(|n| n.key == p.key))>
                            picture(key: p.key, class: "") <span>(p.label)</span>
                        </label>
                    }
                </div>
            </div>
        </details>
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

/// The rating, set in place: five drops, each a submit button that posts
/// `rating` to `action` (tapping the set one again clears it). Plain form
/// posts without JS; pull.js saves in the background and repaints.
/// `rating` 0: not rated (faint drops that invite a tap).
#[component]
pub async fn quick_rating(cx: &Cx, action: String, rating: i64) -> Result<impl View> {
    Ok(view! {
        <form class="quick-rate" method="post" action=(action) data-rating=(rating)>
            <span class="qr-drops" role="group" aria-label=(if rating > 0 { format!("Rating, {rating} of 5") } else { "Rating, not rated".to_owned() })>
                for i in 1..=5i64 {
                    <button type="submit" name="rating" value=(if i == rating { 0 } else { i }) data-v=(i)
                        class=(if i <= rating { "on" } else { "" })
                        aria-pressed=(if i == rating { "true" } else { "false" })
                        aria-label=(if i == rating { format!("{i} of 5, tap to clear") } else { format!("Rate {i} of 5") })
                        title=(if i == rating { "Clear the rating".to_owned() } else { format!("{i} of 5") })>
                        <svg viewBox="0 0 64 72" aria-hidden="true"><path d=(DROP_OUTLINE)></path></svg>
                    </button>
                }
            </span>
            <span class="qr-saved" aria-live="polite"></span>
        </form>
    })
}

/// The rating field: five drops to tap (tap the set one again to clear),
/// for a shot and for a bag alike. `rating` 0: not rated.
#[component]
pub async fn rating_input(cx: &Cx, rating: i64) -> Result<impl View> {
    Ok(view! {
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

/// Makes its form ask first: an in-page dialog with JS, a confirm page
/// without (pull-server's confirm step). `kind` styles the button:
/// "danger" for what can't be undone, "main" for what's merely consequential.
#[component]
pub async fn ask(cx: &Cx, q: impl Into<String> + Send, detail: impl Into<String> + Send, ok: impl Into<String> + Send, kind: &'static str) -> Result<impl View> {
    let (q, detail, ok): (String, String, String) = (q.into(), detail.into(), ok.into());
    Ok(view! {
        <input type="hidden" name="_confirm" value=(q)>
        <input type="hidden" name="_confirm_detail" value=(detail)>
        <input type="hidden" name="_confirm_ok" value=(ok)>
        <input type="hidden" name="_confirm_kind" value=(kind)>
    })
}

/// A redirect after a delete: the page shows "… deleted · Undo".
pub fn undoable(path: &str, trash_id: &str) -> topcoat::router::error::SeeOther {
    back(path, "undo", trash_id)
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
pub async fn password_input(cx: &Cx, id: &'static str, name: &'static str, autocomplete: &'static str, min: Option<u32>) -> Result<impl View> {
    Ok(view! {
        <div class="pw">
            <input id=(id) name=(name) type="password" autocomplete=(autocomplete) required="" minlength=(min) autocapitalize="none" spellcheck="false">
            <button type="button" class="eye" aria-controls=(id) aria-label="Show password" aria-pressed="false" hidden="">
                <svg class="open" viewBox="0 0 24 24" aria-hidden="true"><path d=(EYE)></path><circle cx="12" cy="12" r="3"></circle></svg>
                <svg class="off" viewBox="0 0 24 24" aria-hidden="true"><path d=(EYE)></path><circle cx="12" cy="12" r="3"></circle><path d="M4 4 L20 20"></path></svg>
            </button>
        </div>
    })
}

/// The BLE token field: never filled in, never shown back.
#[component]
pub async fn ble_token_input(cx: &Cx, id: &'static str, required: bool) -> Result<impl View> {
    Ok(view! {
        <div class="pw">
            <input id=(id) name="ble_token" type="password" autocomplete="off" data-1p-ignore="" data-lpignore="true" required=(required) minlength="64" maxlength="64"
                autocapitalize="none" spellcheck="false" placeholder="64 characters">
            <button type="button" class="eye" aria-controls=(id) aria-label="Show token" aria-pressed="false" hidden="">
                <svg class="open" viewBox="0 0 24 24" aria-hidden="true"><path d=(EYE)></path><circle cx="12" cy="12" r="3"></circle></svg>
                <svg class="off" viewBox="0 0 24 24" aria-hidden="true"><path d=(EYE)></path><circle cx="12" cy="12" r="3"></circle><path d="M4 4 L20 20"></path></svg>
            </button>
        </div>
    })
}

/// Line icons in the hub's style: 24 box, 1.5 stroke, round ends, currentColor.
pub fn icon_paths(name: &str) -> &'static str {
    match name {
        "beans" => r#"<path d="M7.5 3.5h9l1.5 3.5v11.5a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V7z"/><path d="M6 7h12"/><path d="M9.5 12.5h5"/>"#,
        "shots" => r#"<path d="M12 3c0 0-6.5 7.6-6.5 11.8a6.5 6.5 0 0 0 13 0C18.5 10.6 12 3 12 3z"/><path d="M9.6 15.4a2.6 2.6 0 0 0 2.6 2.6"/>"#,
        // Brew mode: the dripper with its drop beneath.
        "dripper" => r#"<path d="M4.5 4.5h15L15 13H9z"/><path d="M12 15.5c0 0-2.2 2.6-2.2 4a2.2 2.2 0 0 0 4.4 0c0-1.4-2.2-4-2.2-4z" fill="currentColor" stroke="none"/>"#,
        "stats" => r#"<path d="M5 20V11"/><path d="M10 20V5"/><path d="M15 20v-7"/><path d="M20 20V9"/>"#,
        "settings" => r#"<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>"#,
        "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "edit" => r#"<path d="M4.5 19.5h4l10-10-4-4-10 10z"/><path d="M13 7l4 4"/>"#,
        "back" => r#"<path d="M14.5 5.5 8 12l6.5 6.5"/>"#,
        "next" => r#"<path d="M9.5 5.5 16 12l-6.5 6.5"/>"#,
        "down" => r#"<path d="M6.5 9.5 12 15l5.5-5.5"/>"#,
        "check" => r#"<path d="M5 12.5 9.5 17 19 7"/>"#,
        "archive" => r#"<path d="M4 5h16v4H4z"/><path d="M5.5 9v10h13V9"/><path d="M10 13h4"/>"#,
        "unarchive" => r#"<path d="M4 5h16v4H4z"/><path d="M5.5 9v10h13V9"/><path d="M12 17v-5M9.5 14.5 12 12l2.5 2.5"/>"#,
        // A bag into the freezer: six arms, each tipped with a chevron.
        "freeze" => r#"<path d="M12 3v18M4.2 7.5l15.6 9M4.2 16.5l15.6-9"/><path d="M9.6 3.9 12 6.2l2.4-2.3M17.8 5.9 17 9.1l3.2.9M20.2 14l-3.2.9.8 3.2M14.4 20.1 12 17.8l-2.4 2.3M6.2 18.1 7 14.9 3.8 14M3.8 10 7 9.1l-.8-3.2"/>"#,
        // Out of the freezer: the sun.
        "thaw" => r#"<circle cx="12" cy="12" r="4"/><path d="M12 3v2.2M12 18.8V21M3 12h2.2M18.8 12H21M5.6 5.6l1.6 1.6M16.8 16.8l1.6 1.6M5.6 18.4l1.6-1.6M16.8 7.2l1.6-1.6"/>"#,
        "trash" => r#"<path d="M5 7h14M10 7V4.5h4V7M7 7l1 13h8l1-13"/>"#,
        "rebuy" => r#"<path d="M5 12a7 7 0 0 1 12-4.9M19 12a7 7 0 0 1-12 4.9"/><path d="M17.5 3.5v4h-4M6.5 20.5v-4h4"/>"#,
        "signout" => r#"<path d="M14 4h4.5A1.5 1.5 0 0 1 20 5.5v13a1.5 1.5 0 0 1-1.5 1.5H14"/><path d="M10 8l-4 4 4 4M6 12h10"/>"#,
        "search" => r#"<circle cx="11" cy="11" r="6"/><path d="m20 20-4.5-4.5"/>"#,
        // The Micra from the front, as the hub (`IconKind::Machine`) and the app draw it.
        // A gooseneck kettle: body, lid knob, handle, the long spout.
        "kettle" => r#"<path d="M7.4 8.5h9.2l1.4 10.2a1.3 1.3 0 0 1-1.3 1.5H7.3a1.3 1.3 0 0 1-1.3-1.5z"/><path d="M9.5 8.5a2.5 2 0 0 1 5 0"/><path d="M12 6.5V5.5"/><path d="M17.2 10.8h1.1a1.9 1.9 0 0 1 1.9 1.9v2.6a1.9 1.9 0 0 1-1.9 1.9h-.4"/><path d="M6.6 15.8C3.4 15.6 3.6 9.2 2 7.2"/>"#,
        "machine" => r#"<path d="M7 4H17A2 2 0 0 1 19 6V18A2 2 0 0 1 17 20H7A2 2 0 0 1 5 18V6A2 2 0 0 1 7 4Z"/><path d="M9.5 7.5H14.5V9H9.5ZM14.5 8.25H20.5"/><path d="M12 10.3V12.4"/><path d="M10 13.8H14V16.3A1.5 1.5 0 0 1 12.5 17.8H11.5A1.5 1.5 0 0 1 10 16.3Z"/>"#,
        // The default grinder or kettle, beside its name.
        "star" => r#"<path d="M12 3.8l2.5 5.1 5.6.8-4 4 .9 5.6-5-2.6-5 2.6.9-5.6-4-4 5.6-.8z"/>"#,
        "download" => r#"<path d="M12 4v11M7.5 10.5 12 15l4.5-4.5"/><path d="M5 19.5h14"/>"#,
        "close" => r#"<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>"#,
        // Three dots on the centre line, drawn as zero-length round strokes.
        "more" => r#"<path d="M6 12h.01M12 12h.01M18 12h.01" stroke-width="2.4"/>"#,
        "compare" => r#"<path d="M4 17c3 0 4-10 8-10s5 10 8 10"/><path d="M4 13c3 0 4-3 8-3s5 3 8 3" stroke-dasharray="2 2.5"/>"#,
        "chip" => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2"/><path d="M10 3.5v3M14 3.5v3M10 17.5v3M14 17.5v3M3.5 10h3M3.5 14h3M17.5 10h3M17.5 14h3"/>"#,
        "scale" => r#"<rect x="4" y="9.5" width="16" height="9" rx="2"/><path d="M8 9.5V7.5h8v2"/><path d="M9.5 14h5"/>"#,
        "hub" => r#"<rect x="5" y="3.5" width="14" height="17" rx="4"/><path d="M10 15.5h4"/>"#,
        "phone" => r#"<rect x="7" y="3" width="10" height="18" rx="2.5"/><path d="M11 18h2"/>"#,
        "agent" => r#"<path d="M12 3.5v3M7 8.5h10a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2v-6a2 2 0 0 1 2-2z"/><circle cx="9.5" cy="13.5" r="1"/><circle cx="14.5" cy="13.5" r="1"/>"#,
        "clock" => r#"<circle cx="12" cy="12" r="8"/><path d="M12 7.5V12l3 2"/>"#,
        "globe" => r#"<circle cx="12" cy="12" r="8"/><path d="M4 12h16M12 4c2.5 2.6 2.5 13.4 0 16M12 4c-2.5 2.6-2.5 13.4 0 16"/>"#,
        "user" => r#"<circle cx="12" cy="8.5" r="3.5"/><path d="M5 19.5c1.2-3.3 3.9-5 7-5s5.8 1.7 7 5"/>"#,
        "monitor" => r#"<rect x="3.5" y="4.5" width="17" height="11.5" rx="2"/><path d="M9 20h6M12 16v4"/>"#,
        "bell" => r#"<path d="M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14z"/><path d="M10 20.5a2 2 0 0 0 4 0"/>"#,
        "lock" => r#"<rect x="5" y="10.5" width="14" height="10" rx="2.5"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5"/>"#,
        "key" => r#"<circle cx="8" cy="15" r="3.5"/><path d="M10.5 12.5 19 4M16 7l2.5 2.5M14 9l2 2"/>"#,
        "link" => r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#,
        "photo" => r#"<rect x="3.5" y="6" width="17" height="13" rx="2.5"/><circle cx="12" cy="12.5" r="3.2"/><path d="M8.5 6l1.5-2h4l1.5 2"/>"#,
        "upload" => r#"<path d="M12 15V4M7.5 8.5 12 4l4.5 4.5"/><path d="M5 19.5h14"/>"#,
        "power" => r#"<path d="M12 4v7"/><path d="M7.5 7a7 7 0 1 0 9 0"/>"#,
        "play" => r#"<path d="M8 5.5v13l10.5-6.5z"/>"#,
        "stop" => r#"<rect x="6.5" y="6.5" width="11" height="11" rx="2"/>"#,
        "undo" => r#"<path d="M9 14 4.5 9.5 9 5"/><path d="M4.5 9.5H14a5.5 5.5 0 0 1 0 11h-3"/>"#,
        "signin" => r#"<path d="M14 4h4.5A1.5 1.5 0 0 1 20 5.5v13a1.5 1.5 0 0 1-1.5 1.5H14"/><path d="M10 8l4 4-4 4M4 12h10"/>"#,
        // Read again, reset: the same turn-around arrows as a new bag.
        "refresh" => r#"<path d="M5 12a7 7 0 0 1 12-4.9M19 12a7 7 0 0 1-12 4.9"/><path d="M17.5 3.5v4h-4M6.5 20.5v-4h4"/>"#,
        "copy" => r#"<rect x="8" y="8" width="11" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H7a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h1"/>"#,
        _ => "",
    }
}

/// The filled variants of the main navigation's icons, on the same 24 × 24
/// grid as [`icon_paths`] (design/assets/nav-icons-filled.svg): shown for the
/// current page, the outline for the others.
pub fn icon_paths_filled(name: &str) -> &'static str {
    match name {
        "beans" => r#"<path fill="currentColor" fill-rule="evenodd" d="M7.5 2.7h9a.8.8 0 0 1 .74.48l1.5 3.5a.8.8 0 0 1 .06.32v11.5a2.8 2.8 0 0 1-2.8 2.8H8a2.8 2.8 0 0 1-2.8-2.8V7a.8.8 0 0 1 .06-.32l1.5-3.5a.8.8 0 0 1 .74-.48zM6.6 6.2h10.8v1.6H6.6zM9.5 11.7h5a.8.8 0 0 1 0 1.6h-5a.8.8 0 0 1 0-1.6z"/>"#,
        "shots" => r#"<path fill="currentColor" fill-rule="evenodd" d="M12 1.9c0 0-7.3 8.1-7.3 12.9a7.3 7.3 0 0 0 14.6 0C19.3 10 12 1.9 12 1.9zM8.8 15.4A3.4 3.4 0 0 0 12.2 18.8A.8.8 0 0 0 12.2 17.2A1.8 1.8 0 0 1 10.4 15.4A.8.8 0 0 0 8.8 15.4z"/>"#,
        "stats" => r#"<rect fill="currentColor" x="3.5" y="10" width="3" height="10.8" rx="1.5"/><rect fill="currentColor" x="8.5" y="4" width="3" height="16.8" rx="1.5"/><rect fill="currentColor" x="13.5" y="12" width="3" height="8.8" rx="1.5"/><rect fill="currentColor" x="18.5" y="8" width="3" height="12.8" rx="1.5"/>"#,
        "settings" => r#"<g fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M4 7h9M17 7h3M4 17h3M11 17h9"/></g><circle fill="currentColor" cx="15" cy="7" r="2.8"/><circle fill="currentColor" cx="9" cy="17" r="2.8"/>"#,
        _ => "",
    }
}

/// A main navigation icon: the outline and the filled one, CSS shows the
/// filled one on the current link (`aria-current="page"`).
#[component]
pub async fn nav_icon(cx: &Cx, name: &'static str) -> Result<impl View> {
    Ok(view! {
        <svg class="icon outline" viewBox="0 0 24 24" aria-hidden="true">(topcoat::view::Unescaped::new_unchecked(icon_paths(name)))</svg>
        <svg class="icon filled" viewBox="0 0 24 24" aria-hidden="true">(topcoat::view::Unescaped::new_unchecked(icon_paths_filled(name)))</svg>
    })
}

/// Line art for an empty list, as the app draws it (design/assets): the
/// outline in the muted colour, accents in crema, drawn in once.
pub const EMPTY_CUP: &str = include_str!("../../../design/assets/empty-cup.svg");
pub const EMPTY_BAG: &str = include_str!("../../../design/assets/empty-bag.svg");

/// An empty list: the art, a title and one muted line.
#[component]
pub async fn empty_state(cx: &Cx, art: &'static str, title: &'static str, line: &'static str) -> Result<impl View> {
    Ok(view! {
        <div class="empty">
            <span class="empty-pic" aria-hidden="true">(topcoat::view::Unescaped::new_unchecked(art))</span>
            <p class="empty-title">(title)</p>
            <p class="empty-line">(line)</p>
        </div>
    })
}

/// An icon. Decorative unless `label` is given.
#[component]
pub async fn icon(cx: &Cx, name: &'static str, #[default] label: Option<&'static str>) -> Result<impl View> {
    let paths = icon_paths(name);
    Ok(view! {
        <svg class="icon" viewBox="0 0 24 24" aria-hidden=(if label.is_some() { "false" } else { "true" }) role=(label.map(|_| "img")) aria-label=(label)>
            (topcoat::view::Unescaped::new_unchecked(paths))
        </svg>
    })
}

/// A curve's samples, the same for shots and filter brews: "1964 of 1966".
/// A few lost over Bluetooth is normal and stays quiet; past 5 % an amber dot
/// and the number say so.
#[component]
pub async fn sample_count(cx: &Cx, n: i64, total: i64) -> Result<impl View> {
    let lost = (total - n).max(0);
    let many = lost * 20 > total;
    Ok(view! {
        if many { <span class="dot amber"></span> }
        (n) " of " (total)
        if many { <span class="muted">" · " (lost) " lost over Bluetooth"</span> }
    })
}

/// The star beside a default grinder's or kettle's name, read out as "Default".
#[component]
pub async fn default_mark(cx: &Cx) -> Result<impl View> {
    Ok(view! { <span class="default-mark" title="Default">icon(name: "star", label: Some("Default"))</span> })
}

/// "UTC+1", "UTC−3:30".
pub fn utc_offset(seconds: i64) -> String {
    if seconds == 0 {
        return "UTC".into();
    }
    let sign = if seconds < 0 { '−' } else { '+' };
    let s = seconds.abs();
    if s % 3600 == 0 { format!("UTC{sign}{}", s / 3600) } else { format!("UTC{sign}{}:{:02}", s / 3600, s % 3600 / 60) }
}

/// The time-zone picker: cities by name, with region and current offset.
#[component]
pub async fn zone_select(cx: &Cx, id: &'static str, name: &'static str, selected: String) -> Result<impl View> {
    let now = pull_service::now();
    let mut zones: Vec<(String, String, &'static str)> = pull_domain::zone::ZONES
        .iter()
        .map(|(z, r)| {
            let off = pull_domain::tz::Tz::parse(r).map(|t| t.offset_at(now)).unwrap_or(0);
            (pull_domain::zone::city(z), format!("{} · {}", pull_domain::zone::region(z), utc_offset(off)), *z)
        })
        .collect();
    zones.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(view! {
        <select class="pick" id=(id) name=(name) data-search="Search cities">
            for (city, secondary, zone) in zones {
                <option value=(zone) data-secondary=(secondary) selected=(selected == zone)>(city)</option>
            }
        </select>
    })
}

/// New tokens wait here for one page view, so a token never sits in a URL.
static NEW_TOKENS: std::sync::Mutex<Vec<(String, String, String, i64)>> = std::sync::Mutex::new(Vec::new());

/// Keep a fresh token for the next page view; returns the key for `?token=`.
pub fn stash_token(label: &str, token: String) -> String {
    let key = pull_domain::new_id();
    if let Ok(mut v) = NEW_TOKENS.lock() {
        let now = pull_service::now();
        v.retain(|t| now - t.3 < 300);
        v.push((key.clone(), label.to_owned(), token, now));
    }
    key
}

/// The stashed (label, token) for a key, once.
pub fn take_token(key: &str) -> Option<(String, String)> {
    let mut v = NEW_TOKENS.lock().ok()?;
    let i = v.iter().position(|t| t.0 == key)?;
    let (_, label, token, _) = v.remove(i);
    Some((label, token))
}

#[cfg(test)]
mod rest_bar_tests {
    #[test]
    fn the_scale_leaves_room_past_the_window() {
        // 7–14: scale max(14 + 3.5, min(4, 28)) = 17.5.
        let b = super::rest_bar_at("Resting, ready in 4 days".into(), "dot amber", 3, 7, 14);
        assert!((b.window_left - 40.0).abs() < 1e-9 && (b.window_width - 40.0).abs() < 1e-9 && (b.today - 100.0 * 3.0 / 17.5).abs() < 1e-9, "{b:?}");
        assert!(!b.in_window);
        // Short window: at least 3 days after it. 2–4 → 7.
        let b = super::rest_bar_at("x".into(), "dot green", 3, 2, 4);
        assert!((b.today - 100.0 * 3.0 / 7.0).abs() < 1e-9 && b.in_window);
        // Long past: grows with age up to twice the window's end. 7–14, day 25 → 26; day 40 → 28.
        assert!((super::rest_bar_at("x".into(), "dot grey", 25, 7, 14).today - 100.0 * 25.0 / 26.0).abs() < 1e-9);
        assert_eq!(super::rest_bar_at("x".into(), "dot grey", 40, 7, 14).today, 100.0);
        let b = super::rest_bar_at("Past its best".into(), "dot grey", 20, 7, 14);
        assert_eq!(b.aria(), "Rest: Past its best. Day 20 off roast, window 7 to 14 days.");
    }
}

pub fn apple_platform_label(platform: Option<&str>) -> Option<&'static str> {
    match platform {
        Some("watch") => Some("Apple Watch"),
        Some("iphone") => Some("iPhone"),
        Some("ipad") => Some("iPad"),
        _ => None,
    }
}

/// "seen 3 min ago" and the dot class for it, the same meaning everywhere:
/// green within the hour, grey within the day, amber after that or never.
pub fn seen(t: Option<i64>) -> (String, &'static str) {
    let Some(t) = t else { return ("never seen".into(), "dot amber") };
    let ago = pull_service::now() - t;
    let text = match ago {
        a if a < 90 => "seen just now".to_owned(),
        a if a < 3600 => format!("seen {} min ago", a / 60),
        a if a < 86400 => format!("seen {} h ago", a / 3600),
        a if a < 2 * 86400 => "seen 1 day ago".to_owned(),
        a => format!("seen {} days ago", a / 86400),
    };
    (text, if ago < 3600 { "dot green" } else if ago > 86400 { "dot amber" } else { "dot grey" })
}

/// A hub's last battery report as the hub words it: "73%", "73%, charging",
/// "100%, on USB". `None` before the first report (older firmware).
pub fn battery_text(percent: Option<i64>, power: Option<&str>) -> Option<String> {
    match (percent, power) {
        (Some(p), Some("charging")) => Some(format!("{p}%, charging")),
        (Some(p), Some("charged")) => Some(format!("{p}%, on USB")),
        (Some(p), _) => Some(format!("{p}%")),
        (None, Some("charging")) => Some("Charging".into()),
        (None, Some("charged")) => Some("On USB".into()),
        (None, _) => None,
    }
}

/// Low as the hub's own warning has it (its default threshold): on battery
/// at 15% or less.
pub fn battery_low(percent: Option<i64>, power: Option<&str>) -> bool {
    percent.is_some_and(|p| p <= 15) && power.is_none_or(|p| p == "battery")
}

/// A one-time token card.
#[component]
pub async fn token_card(cx: &Cx, label: String, token: String, hint: &'static str) -> Result<impl View> {
    Ok(view! {
        <div class="card token-card rise">
            <div class="section-head"><h2>"Token for " (&label)</h2></div>
            <p class="secondary">(hint)</p>
            <div class="token" id="new-token">(&token)</div>
            <div class="actions"><button class="pill small" type="button" data-copy="new-token">icon(name: "copy") "Copy"</button></div>
        </div>
    })
}

/// "Safari on iPhone" from a user agent (good enough for a sessions list).
pub fn browser_label(ua: &str) -> String {
    let browser = if ua.contains("Edg/") {
        "Edge"
    } else if ua.contains("Firefox/") || ua.contains("FxiOS") {
        "Firefox"
    } else if ua.contains("Chrome/") || ua.contains("CriOS") {
        "Chrome"
    } else if ua.contains("Safari/") {
        "Safari"
    } else {
        ""
    };
    let os = if ua.contains("iPhone") {
        "iPhone"
    } else if ua.contains("iPad") {
        "iPad"
    } else if ua.contains("Android") {
        "Android"
    } else if ua.contains("Mac OS X") || ua.contains("Macintosh") {
        "Mac"
    } else if ua.contains("Windows") {
        "Windows"
    } else if ua.contains("Linux") {
        "Linux"
    } else {
        ""
    };
    match (browser, os) {
        ("", "") => "A browser".into(),
        (b, "") => b.into(),
        ("", o) => format!("Browser on {o}"),
        (b, o) => format!("{b} on {o}"),
    }
}

/// "Password", "Passkey", "Single sign-on".
pub fn method_label(m: &str) -> &'static str {
    match m {
        "passkey" => "Passkey",
        "oidc" => "Single sign-on",
        _ => "Password",
    }
}

/// "Everything but firmware", "firmware:serve, firmware:upload", …
pub fn scope_summary(scopes: &str) -> String {
    let have: Vec<&str> = scopes.split_whitespace().collect();
    let defaults = pull_domain::scopes::assistant_defaults();
    if have.is_empty() {
        return "No rights".into();
    }
    if defaults.iter().all(|d| have.contains(d)) {
        let extra: Vec<&str> = have.iter().filter(|s| !defaults.contains(s)).copied().collect();
        return if extra.is_empty() { "Everything but firmware".into() } else { format!("Everything but firmware, and {}", extra.join(", ")) };
    }
    have.join(", ")
}
