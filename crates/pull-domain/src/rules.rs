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

/// The grind a new shot starts from: the same bag's last grind, else the last
/// grind of an earlier bag of the same coffee (same name and roaster).
pub fn default_grind(same_bag: Option<String>, same_coffee: Option<String>) -> String {
    same_bag.filter(|g| !g.is_empty()).or(same_coffee.filter(|g| !g.is_empty())).unwrap_or_default()
}

/// Matching a hub-saved shot for a phone rating (decided: identical
/// duration, start within 5 s).
pub const MATCH_WINDOW_S: i64 = 5;

pub fn shots_match(duration_a: i64, start_a: Option<Unix>, duration_b: i64, start_b: Option<Unix>, window_s: i64) -> bool {
    duration_a == duration_b && matches!((start_a, start_b), (Some(a), Some(b)) if (a - b).abs() <= window_s)
}

/// "About N shots left" from the bag size, the dose and the doses used.
pub fn shots_left(bag_g: Option<i64>, dose_dg: Option<i64>, used_dg: i64) -> Option<i64> {
    let bag_dg = bag_g? * 10;
    let dose = dose_dg.filter(|d| *d > 0)?;
    Some(((bag_dg - used_dg).max(0)) / dose)
}

/// Days between a roast date (`YYYY-MM-DD`) and a day number (days since the
/// epoch, in the hub's time zone).
pub fn days_off_roast(roast_date: &str, today: i64) -> Option<i64> {
    let (y, rest) = roast_date.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    Some(today - days_from_civil(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?))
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
    fn grind_carries_over() {
        assert_eq!(default_grind(Some("2.5".into()), Some("1.8".into())), "2.5");
        assert_eq!(default_grind(None, Some("1.8".into())), "1.8");
        assert_eq!(default_grind(Some(String::new()), None), "");
    }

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
        assert_eq!(shots_left(Some(250), Some(180), 7 * 180), Some(6));
    }
}
