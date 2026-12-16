//! Rules shared by every front door.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Unix;

/// The hub state version: first 16 hex of SHA-256 over the state body
/// without `server_time` (pull-hub/docs/hub-api.md: "changes whenever this
/// content changes").
pub fn state_version(body_without_time: &Value) -> String {
    let s = serde_json::to_string(body_without_time).unwrap_or_default();
    hex::encode(Sha256::digest(s.as_bytes()))[..16].to_owned()
}

/// Matching a hub-saved shot for a phone rating (decided: identical
/// duration, start within 5 s).
pub const MATCH_WINDOW_S: i64 = 5;

pub fn shots_match(duration_a: i64, start_a: Option<Unix>, duration_b: i64, start_b: Option<Unix>, window_s: i64) -> bool {
    duration_a == duration_b && matches!((start_a, start_b), (Some(a), Some(b)) if (a - b).abs() <= window_s)
}

/// A filter brew's dose when the bag has no brews to go by, 0.1 g.
pub const FILTER_DOSE_DG: i64 = 150;

/// The middle of a few recent doses ("180,182,220" → 182), so one odd
/// brew doesn't swing the count. None for an empty list.
pub fn typical_dose(doses: &[i64]) -> Option<i64> {
    let mut d: Vec<i64> = doses.iter().copied().filter(|d| *d > 0).collect();
    if d.is_empty() {
        return None;
    }
    d.sort_unstable();
    let n = d.len();
    Some(if n % 2 == 1 { d[n / 2] } else { (d[n / 2 - 1] + d[n / 2]) / 2 })
}

/// What a bag has left: grams, and about how many shots and/or brews.
/// The counts follow how the bag is used: shots if it has shots, brews if
/// it has brews, both if both; with neither yet, its roast type says
/// (espresso → shots, filter → brews, omni → both, none → shots).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BagLeft {
    /// None without a bag size.
    pub grams_left_dg: Option<i64>,
    pub shots_left: Option<i64>,
    pub brews_left: Option<i64>,
}

pub struct BagUse<'a> {
    pub bag_g: Option<i64>,
    pub used_dg: i64,
    pub shots: i64,
    pub brews: i64,
    pub roasting_type: Option<&'a str>,
    /// The bag's recent espresso doses, newest first.
    pub shot_doses: &'a [i64],
    pub brew_doses: &'a [i64],
    /// The bag's espresso dose setting.
    pub dose_dg: Option<i64>,
}

pub fn bag_left(u: &BagUse) -> BagLeft {
    let Some(bag_g) = u.bag_g else { return BagLeft::default() };
    let left = (bag_g * 10 - u.used_dg).max(0);
    let (by_shots, by_brews) = match (u.shots > 0, u.brews > 0) {
        (true, true) => (true, true),
        (true, false) => (true, false),
        (false, true) => (false, true),
        (false, false) => match u.roasting_type {
            Some("filter") => (false, true),
            Some("omni") => (true, true),
            _ => (true, false),
        },
    };
    let shot_dose = typical_dose(u.shot_doses).or(u.dose_dg.filter(|d| *d > 0));
    let brew_dose = typical_dose(u.brew_doses).unwrap_or(FILTER_DOSE_DG);
    BagLeft {
        grams_left_dg: Some(left),
        shots_left: if by_shots { shot_dose.map(|d| left / d) } else { None },
        brews_left: if by_brews { Some(left / brew_dose) } else { None },
    }
}

/// "112 g left · about 6 shots or 7 brews"; without a bag size, what was
/// made: "8 shots · 3 brews". Empty when there's nothing to say.
pub fn bag_left_text(l: &BagLeft, shots: i64, brews: i64) -> String {
    fn n(k: i64, one: &str, many: &str) -> String {
        if k == 1 { format!("1 {one}") } else { format!("{k} {many}") }
    }
    match l.grams_left_dg {
        Some(g) => {
            let mut s = format!("{} g left", g / 10);
            if g > 0 {
                let counts: Vec<String> = [l.shots_left.map(|k| n(k, "shot", "shots")), l.brews_left.map(|k| n(k, "brew", "brews"))].into_iter().flatten().collect();
                if !counts.is_empty() {
                    s.push_str(" · about ");
                    s.push_str(&counts.join(" or "));
                }
            }
            s
        }
        None => [(shots > 0).then(|| n(shots, "shot", "shots")), (brews > 0).then(|| n(brews, "brew", "brews"))].into_iter().flatten().collect::<Vec<_>>().join(" · "),
    }
}

/// Days between a roast date (`YYYY-MM-DD`) and a day number (days since the
/// epoch, in the hub's time zone).
pub fn days_off_roast(roast_date: &str, today: i64) -> Option<i64> {
    Some(today - parse_day(roast_date)?)
}

/// A civil date (`YYYY-MM-DD`) as days since the epoch.
pub fn parse_day(date: &str) -> Option<i64> {
    let (y, rest) = date.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    Some(days_from_civil(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?))
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The inverse of [`days_from_civil`].
pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching() {
        assert!(shots_match(286, Some(100), 286, Some(104), MATCH_WINDOW_S));
        assert!(!shots_match(286, Some(100), 287, Some(100), MATCH_WINDOW_S));
        assert!(!shots_match(286, Some(100), 286, Some(106), MATCH_WINDOW_S));
        assert!(!shots_match(286, None, 286, Some(100), MATCH_WINDOW_S));
    }

    #[test]
    fn dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(days_from_civil(2026, 11, 26)), (2026, 11, 26));
        assert_eq!(days_off_roast("2026-11-10", days_from_civil(2026, 11, 26)), Some(16));
    }

    #[test]
    fn what_a_bag_has_left() {
        let u = |shots, brews, rt, sd: &'static [i64], bd: &'static [i64]| BagUse { bag_g: Some(250), used_dg: 1380, shots, brews, roasting_type: rt, shot_doses: sd, brew_doses: bd, dose_dg: Some(180) };
        // 112 g left: espresso bag by its shots' typical dose (18 g).
        let l = bag_left(&u(4, 0, None, &[180, 180, 220, 175], &[]));
        assert_eq!(l, BagLeft { grams_left_dg: Some(1120), shots_left: Some(6), brews_left: None });
        assert_eq!(bag_left_text(&l, 4, 0), "112 g left · about 6 shots");
        // Filter brews only, 16 g each.
        let l = bag_left(&u(0, 3, Some("espresso"), &[], &[160, 160, 150]));
        assert_eq!(bag_left_text(&l, 0, 3), "112 g left · about 7 brews");
        // Both: either/or.
        let l = bag_left(&u(2, 2, None, &[180, 180], &[160, 160]));
        assert_eq!(bag_left_text(&l, 2, 2), "112 g left · about 6 shots or 7 brews");
        // Nothing made yet: the roast type; filter falls back to 15 g.
        assert_eq!(bag_left(&u(0, 0, Some("filter"), &[], &[])).brews_left, Some(7));
        assert_eq!(bag_left(&u(0, 0, Some("omni"), &[], &[])).shots_left, Some(6));
        // Used up, and no bag size.
        let mut e = u(1, 0, None, &[180], &[]);
        e.used_dg = 3000;
        assert_eq!(bag_left_text(&bag_left(&e), 1, 0), "0 g left");
        let mut nb = u(8, 3, None, &[180], &[150]);
        nb.bag_g = None;
        assert_eq!(bag_left_text(&bag_left(&nb), 8, 3), "8 shots · 3 brews");
        assert_eq!(typical_dose(&[]), None);
        assert_eq!(typical_dose(&[180, 200]), Some(190));
    }
}
