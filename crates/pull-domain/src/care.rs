//! Machine care: the log's kinds, and when a backflush is due.
//!
//! One unit per machine (shots or days); backflush and detergent backflush
//! each have their own interval in it. Defaults for home use:
//!
//! - Clive Coffee: detergent backflush every two weeks to a month at home.
//! - Home-Barista users: water backflush about weekly, detergent every 2–4
//!   weeks.
//! - Seattle Coffee Gear's "water every day or two, detergent every 1–3
//!   weeks" and La Marzocco's Linea Micra manual (§7: the detergent clean in
//!   the daily schedule, "based upon a moderate to average use (5-20) cups
//!   per day", to be adjusted for less use) fit heavy use or a café, not a
//!   home machine.
//!
//! So in shots (the default unit): backflush every 20, detergent every 60;
//! in days: backflush every 7, detergent every 21.

/// What the log holds. `backflush` is with water; `detergent` is a
/// detergent backflush (it ends with water, so it counts as both).
pub const KINDS: [(&str, &str); 8] = [
    ("backflush", "Backflush"),
    ("detergent", "Detergent backflush"),
    ("flush", "Flush"),
    ("water_filter", "Water filter"),
    ("gasket", "Group gasket"),
    ("shower_screen", "Shower screen"),
    ("descale", "Descaling"),
    ("other", "Other"),
];

/// Kinds the hub reports.
pub const HUB_KINDS: [&str; 3] = ["flush", "backflush", "detergent"];

pub fn is_kind(k: &str) -> bool {
    KINDS.iter().any(|(x, _)| *x == k)
}

pub fn kind_label(k: &str) -> &'static str {
    KINDS.iter().find(|(x, _)| *x == k).map(|(_, l)| *l).unwrap_or("Care")
}

pub const UNITS: [&str; 2] = ["shots", "days"];

/// (backflush, detergent) defaults for a unit.
pub fn defaults(unit: &str) -> (i64, i64) {
    if unit == "days" { (7, 21) } else { (20, 60) }
}

/// The largest interval accepted.
pub const MAX_EVERY: i64 = 1000;

/// Due after `every` (shots or days) since the last; `left` is what remains (0 when due).
pub fn due(every: i64, since: i64) -> (bool, i64) {
    (since >= every, (every - since).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        assert_eq!(defaults("shots"), (20, 60));
        assert_eq!(defaults("days"), (7, 21));
        assert_eq!(due(10, 12), (true, 0));
        assert_eq!(due(50, 10), (false, 40));
        assert!(is_kind("detergent") && !is_kind("rinse"));
        assert_eq!(kind_label("gasket"), "Group gasket");
    }
}
