//! Dates as people read them, worded like the iOS app, in the owner's time
//! zone. Every page goes through here so the wording can't drift:
//!
//! - a day: "Today", "Yesterday", the weekday within the last week
//!   ("Tuesday"), else "9 Dec", with the year only when it isn't this year
//!   ("9 Dec 2025");
//! - a moment: the same day label with the time where it matters,
//!   "Yesterday, 08:14", or just "08:14" under a day heading;
//! - a bag's roast, freeze or thaw day: the day with its age,
//!   "16 Nov · 25 days ago".
//!
//! [`when`] renders any of them as `<time datetime="…" title="…">`, keeping the
//! exact value and the full date at hand. ISO (YYYY-MM-DD) stays in storage,
//! the API and form values; it is never what a person reads.

use pull_domain::rules::{civil_from_days, days_from_civil};
use pull_domain::tz::Tz;
use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const MONTHS_FULL: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
// Day 0 (1970-01-01) was a Thursday.
const WEEKDAYS: [&str; 7] = ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"];

fn weekday(day: i64) -> &'static str {
    WEEKDAYS[day.rem_euclid(7) as usize]
}

/// "9 Dec", or "9 Dec 2025" when it isn't this year. No relative words: for
/// days ahead, chart ticks and other places where "Tuesday" would mislead.
pub fn plain_day(day: i64, today: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    let (ty, _, _) = civil_from_days(today);
    if y == ty { format!("{d} {}", MONTHS[(m - 1) as usize]) } else { format!("{d} {} {y}", MONTHS[(m - 1) as usize]) }
}

/// "Today", "Yesterday", "Tuesday" (up to six days back, so a weekday never
/// means two days), "Tomorrow", else [`plain_day`].
pub fn day_text(day: i64, today: i64) -> String {
    match today - day {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        -1 => "Tomorrow".into(),
        2..=6 => weekday(day).into(),
        _ => plain_day(day, today),
    }
}

/// "Wednesday 9 December 2026": the tooltip.
pub fn full_day(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{} {d} {} {y}", weekday(day), MONTHS_FULL[(m - 1) as usize])
}

/// "2026-12-09".
pub fn iso_day(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!("{y:04}-{m:02}-{d:02}")
}

/// A day from an ISO date ("2026-12-09"); `None` for anything else.
pub fn parse_iso(iso: &str) -> Option<i64> {
    let day = pull_domain::rules::parse_day(iso.trim())?;
    (iso_day(day) == iso.trim()).then_some(day)
}

/// "08:14".
pub fn clock_text(tz: &Tz, t: i64) -> String {
    let (h, m) = tz.hm(t);
    format!("{h:02}:{m:02}")
}

/// How long ago a day was: "today", "1 day ago", "25 days ago", "in 3 days".
pub fn age(days: i64) -> String {
    match days {
        0 => "today".into(),
        1 => "1 day ago".into(),
        -1 => "tomorrow".into(),
        n if n > 1 => format!("{n} days ago"),
        n => format!("in {} days", -n),
    }
}

/// A date or moment ready to show: what to read, the exact value for
/// `datetime`, and the full date for the tooltip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dated {
    pub text: String,
    pub iso: String,
    pub full: String,
}

impl Dated {
    /// A day: "Today", "Tuesday", "9 Dec".
    pub fn day(day: i64, today: i64) -> Dated {
        Dated { text: day_text(day, today), iso: iso_day(day), full: full_day(day) }
    }

    /// An ISO date as a day label; `None` when it isn't one.
    pub fn date(iso: &str, today: i64) -> Option<Dated> {
        parse_iso(iso).map(|d| Dated::day(d, today))
    }

    /// A bag's roast, freeze or thaw day with its age: "16 Nov · 25 days ago"
    /// (the date itself, never "Tuesday", so the two halves don't repeat).
    pub fn aged(iso: &str, today: i64) -> Option<Dated> {
        let day = parse_iso(iso)?;
        Some(Dated { text: format!("{} · {}", plain_day(day, today), age(today - day)), iso: iso_day(day), full: full_day(day) })
    }

    /// A moment shown as its day: "Yesterday", "9 Dec".
    pub fn on(tz: &Tz, t: i64) -> Dated {
        let today = tz.day(pull_service::now());
        Dated { text: day_text(tz.day(t), today), iso: instant_iso(tz, t), full: full_moment(tz, t) }
    }

    /// A moment with its time: "Yesterday, 08:14".
    pub fn at(tz: &Tz, t: i64) -> Dated {
        let today = tz.day(pull_service::now());
        Dated { text: format!("{}, {}", day_text(tz.day(t), today), clock_text(tz, t)), iso: instant_iso(tz, t), full: full_moment(tz, t) }
    }

    /// Only the time, under a heading that already names the day: "08:14".
    pub fn clock(tz: &Tz, t: i64) -> Dated {
        Dated { text: clock_text(tz, t), iso: instant_iso(tz, t), full: full_moment(tz, t) }
    }

    /// Lower-case "today", "yesterday", "tomorrow" for the middle of a
    /// sentence ("Added today"); weekdays and months keep their capital.
    pub fn lower(mut self) -> Dated {
        for w in ["Today", "Yesterday", "Tomorrow"] {
            if let Some(rest) = self.text.strip_prefix(w) {
                self.text = format!("{}{rest}", w.to_lowercase());
                break;
            }
        }
        self
    }
}

/// "2026-12-09T08:14+01:00": local time with its offset.
fn instant_iso(tz: &Tz, t: i64) -> String {
    let off = tz.offset_at(t);
    let sign = if off < 0 { '-' } else { '+' };
    let a = off.abs();
    format!("{}T{}{sign}{:02}:{:02}", iso_day(tz.day(t)), clock_text(tz, t), a / 3600, a % 3600 / 60)
}

/// "Wednesday 9 December 2026, 08:14".
fn full_moment(tz: &Tz, t: i64) -> String {
    format!("{}, {}", full_day(tz.day(t)), clock_text(tz, t))
}

/// `<time datetime="2026-12-09" title="Wednesday 9 December 2026">Wednesday</time>`.
#[component]
pub async fn when(cx: &Cx, d: Dated) -> Result<impl View> {
    Ok(view! { <time datetime=(&d.iso) title=(&d.full)>(&d.text)</time> })
}

/// A date field: the browser's date picker (it shows the date the way the
/// device writes dates; the value stays ISO), and under it what an empty
/// field means ("Unknown", "Still frozen"), kept current by pull.js.
/// `needs`: the id of another date field that must be set for the empty
/// meaning to apply (Thawed only means "Still frozen" once Frozen is set),
/// and `needs_set` whether it is now.
#[component]
pub async fn date_input(
    cx: &Cx,
    id: &'static str,
    name: &'static str,
    value: Option<String>,
    unset: &'static str,
    #[default] needs: Option<&'static str>,
    #[default] needs_set: bool,
) -> Result<impl View> {
    let value = value.unwrap_or_default();
    let note = format!("{id}-unset");
    Ok(view! {
        <input id=(id) name=(name) type="date" value=(&value) aria-describedby=(&note)>
        <span class="unset" id=(&note) data-unset-for=(id) data-unset-needs=(needs) hidden=(!value.is_empty() || (needs.is_some() && !needs_set))>(unset)</span>
    })
}

/// A day typed into a search: "today", "yesterday", a weekday of the last
/// week ("tuesday", "tue"), "9 Dec", "9 December 2025", "9.12.2026" or ISO.
/// A day and month without a year is the latest one not after today.
pub fn parse_day(term: &str, today: i64) -> Option<i64> {
    let t = term.trim().to_lowercase();
    match t.as_str() {
        "today" => return Some(today),
        "yesterday" => return Some(today - 1),
        _ => {}
    }
    if t.len() >= 3
        && let Some(back) = (0..7).find(|b| weekday(today - b).to_lowercase().starts_with(&t))
    {
        return Some(today - back);
    }
    let valid = |y: i64, m: i64, d: i64| {
        ((1..=9999).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d) && civil_from_days(days_from_civil(y, m, d)) == (y, m, d)).then(|| days_from_civil(y, m, d))
    };
    let num = |s: &str| s.parse::<i64>().ok();
    if let [y, m, d] = t.split('-').collect::<Vec<_>>()[..] {
        return valid(num(y)?, num(m)?, num(d)?);
    }
    if let [d, m, y] = t.split('.').map(str::trim).collect::<Vec<_>>()[..] {
        return valid(num(y)?, num(m)?, num(d)?);
    }
    // "9 Dec", "9 december 2025", "dec 9".
    let words: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect();
    let month = |w: &str| (w.len() >= 3).then(|| MONTHS_FULL.iter().position(|m| m.to_lowercase().starts_with(w))).flatten().map(|i| i as i64 + 1);
    let (d, m, y) = match words[..] {
        [a, b] => match (num(a), month(b), month(a), num(b)) {
            (Some(d), Some(m), _, _) | (_, _, Some(m), Some(d)) => (d, m, None),
            _ => return None,
        },
        [a, b, c] => match (num(a), month(b), month(a), num(b)) {
            (Some(d), Some(m), _, _) | (_, _, Some(m), Some(d)) => (d, m, Some(num(c)?)),
            _ => return None,
        },
        _ => return None,
    };
    match y {
        Some(y) => valid(y, m, d),
        None => {
            let (ty, _, _) = civil_from_days(today);
            valid(ty, m, d).filter(|n| *n <= today).or_else(|| valid(ty - 1, m, d))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i64, m: i64, d: i64) -> i64 {
        days_from_civil(y, m, d)
    }

    #[test]
    fn day_labels() {
        let today = day(2026, 12, 11); // a Friday
        assert_eq!(day_text(today, today), "Today");
        assert_eq!(day_text(today - 1, today), "Yesterday");
        assert_eq!(day_text(today - 2, today), "Wednesday");
        assert_eq!(day_text(today - 6, today), "Saturday");
        assert_eq!(day_text(today - 7, today), "4 Dec");
        assert_eq!(day_text(today + 1, today), "Tomorrow");
        assert_eq!(day_text(today + 5, today), "16 Dec");
        assert_eq!(day_text(day(2025, 12, 9), today), "9 Dec 2025");
        assert_eq!(full_day(day(2026, 12, 9)), "Wednesday 9 December 2026");
    }

    #[test]
    fn aged_dates() {
        let today = day(2026, 12, 11);
        assert_eq!(Dated::aged("2026-11-16", today).unwrap().text, "16 Nov · 25 days ago");
        assert_eq!(Dated::aged("2026-12-10", today).unwrap().text, "10 Dec · 1 day ago");
        assert_eq!(Dated::aged("2026-12-11", today).unwrap().text, "11 Dec · today");
        assert_eq!(Dated::aged("2025-12-20", today).unwrap().text, "20 Dec 2025 · 356 days ago");
        assert_eq!(Dated::aged("2026-12-13", today).unwrap().text, "13 Dec · in 2 days");
        assert_eq!(Dated::aged("2026-12-11", today).unwrap().iso, "2026-12-11");
        assert!(Dated::aged("soon", today).is_none());
        assert!(Dated::aged("2026-02-30", today).is_none());
    }

    #[test]
    fn moments() {
        let tz = Tz::parse("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        let t = (day(2026, 12, 9) * 86400) + 7 * 3600 + 14 * 60; // 08:14 CET
        let d = Dated::clock(&tz, t);
        assert_eq!(d.text, "08:14");
        assert_eq!(d.iso, "2026-12-09T08:14+01:00");
        assert_eq!(d.full, "Wednesday 9 December 2026, 08:14");
        assert_eq!(Dated { text: "Yesterday, 08:14".into(), iso: String::new(), full: String::new() }.lower().text, "yesterday, 08:14");
        assert_eq!(Dated { text: "Tuesday".into(), iso: String::new(), full: String::new() }.lower().text, "Tuesday");
    }

    #[test]
    fn typed_days() {
        let today = day(2026, 12, 11);
        assert_eq!(parse_day("today", today), Some(today));
        assert_eq!(parse_day("Yesterday", today), Some(today - 1));
        assert_eq!(parse_day("wednesday", today), Some(day(2026, 12, 9)));
        assert_eq!(parse_day("fri", today), Some(today));
        assert_eq!(parse_day("9 Dec", today), Some(day(2026, 12, 9)));
        assert_eq!(parse_day("Dec 9", today), Some(day(2026, 12, 9)));
        assert_eq!(parse_day("20 dec", today), Some(day(2025, 12, 20)));
        assert_eq!(parse_day("9 December 2025", today), Some(day(2025, 12, 9)));
        assert_eq!(parse_day("9.12.2026", today), Some(day(2026, 12, 9)));
        assert_eq!(parse_day("2026-12-09", today), Some(day(2026, 12, 9)));
        assert_eq!(parse_day("2026-02-30", today), None);
        assert_eq!(parse_day("hartume", today), None);
        assert_eq!(parse_day("de", today), None);
    }
}
