//! Roast degree and the resting window for espresso.
//!
//! Three degrees, like the groups Beanconqueror files its 13 named roasts
//! under (`ROASTS_ENUM`: Cinnamon … Moderate-Light are light, City … Full
//! City medium, Full City+ … French dark). Beanconqueror has no resting
//! window, so the windows here come from roasters' guidance:
//!
//! - Simon & Bearns, "Coffee Degassing: How long should filter coffee and
//!   espresso rest?": espresso rests light 10–21 days, medium 7–14, dark
//!   3–10; dark roasts degas faster but are more susceptible to staling.
//! - La Cabra, "Resting coffee", citing "Time-Resolved Gravimetric Method To
//!   Assess Degassing of Roasted Coffee" (PubMed 29091435): roast degree
//!   matters more than roast speed; light roasts are still degassing a
//!   month after roasting. Their own light espresso peaks around 30 days.
//!
//! The window is a starting point (density, size and processing move it),
//! so it is only shown when the owner set a degree.

/// Stored values and how they read.
pub const LEVELS: [(&str, &str); 3] = [("light", "Light"), ("medium", "Medium"), ("dark", "Dark")];

pub fn is_level(s: &str) -> bool {
    LEVELS.iter().any(|(k, _)| *k == s)
}

pub fn level_label(s: &str) -> Option<&'static str> {
    LEVELS.iter().find(|(k, _)| *k == s).map(|(_, l)| *l)
}

/// Days after roasting the espresso window opens and closes (inclusive).
pub fn rest_days(level: &str) -> Option<(i64, i64)> {
    match level {
        "light" => Some((10, 21)),
        "medium" => Some((7, 14)),
        "dark" => Some((3, 10)),
        _ => None,
    }
}

/// Where a bag is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// Too fresh: ready in this many days.
    Resting { ready_in: i64 },
    /// In its window; the last good day is this many days away (0: today).
    Window { days_left: i64 },
    /// Past its window by this many days.
    Past { days: i64 },
}

impl Rest {
    pub fn key(self) -> &'static str {
        match self {
            Rest::Resting { .. } => "resting",
            Rest::Window { .. } => "window",
            Rest::Past { .. } => "past",
        }
    }

    /// "Resting, ready in 3 days", "In its window, 5 days left", "Past its best".
    pub fn label(self) -> String {
        let days = |n: i64| if n == 1 { "1 day".to_owned() } else { format!("{n} days") };
        match self {
            Rest::Resting { ready_in } => format!("Resting, ready in {}", days(ready_in)),
            Rest::Window { days_left: 0 } => "In its window, last day".to_owned(),
            Rest::Window { days_left } => format!("In its window, {} left", days(days_left)),
            Rest::Past { .. } => "Past its best".to_owned(),
        }
    }
}

/// The bag's state `days` after roasting (see [`crate::rules::days_off_roast`]).
pub fn rest(level: &str, days: i64) -> Option<Rest> {
    let (from, to) = rest_days(level)?;
    Some(if days < from {
        Rest::Resting { ready_in: from - days }
    } else if days <= to {
        Rest::Window { days_left: to - days }
    } else {
        Rest::Past { days: days - to }
    })
}

/// A degree the roaster's words name ("light roast", "Medium-Röstung",
/// "dark roasted"…), to suggest; the owner confirms it. None when unclear
/// or more than one is named. "Medium-light" and "medium-dark" count as
/// medium.
pub fn suggest_level(text: &str) -> Option<&'static str> {
    let t = text.to_lowercase();
    let near = |word: &str| -> bool {
        let roastish = ["roast", "röst", "geröst"];
        t.match_indices(word).any(|(i, _)| {
            let after = &t[i + word.len()..];
            let after = after.trim_start_matches([' ', '-']);
            roastish.iter().any(|r| after.starts_with(r))
        })
    };
    let medium = near("medium") || near("mittel") || near("medium-light") || near("medium-dark");
    let light = !medium && (near("light") || near("hell") || near("helle") || near("heller"));
    let dark = !medium && (near("dark") || near("dunkel") || near("dunkle") || near("dunkler"));
    match (light, medium, dark) {
        (true, false, false) => Some("light"),
        (false, true, false) => Some("medium"),
        (false, false, true) => Some("dark"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows() {
        assert_eq!(rest("light", 7), Some(Rest::Resting { ready_in: 3 }));
        assert_eq!(rest("light", 10), Some(Rest::Window { days_left: 11 }));
        assert_eq!(rest("medium", 14), Some(Rest::Window { days_left: 0 }));
        assert_eq!(rest("dark", 12), Some(Rest::Past { days: 2 }));
        assert_eq!(rest("", 5), None);
        assert_eq!(rest("light", 7).unwrap().label(), "Resting, ready in 3 days");
        assert_eq!(rest("medium", 13).unwrap().label(), "In its window, 1 day left");
        assert_eq!(rest("dark", 30).unwrap().label(), "Past its best");
    }

    #[test]
    fn suggestions() {
        assert_eq!(suggest_level("A light roast for filter and espresso"), Some("light"));
        assert_eq!(suggest_level("Medium-light roast, juicy"), Some("medium"));
        assert_eq!(suggest_level("Dark-roasted Italian blend"), Some("dark"));
        assert_eq!(suggest_level("Helle Röstung"), Some("light"));
        assert_eq!(suggest_level("dunkle Röstung"), Some("dark"));
        assert_eq!(suggest_level("Notes of dark chocolate"), None);
        assert_eq!(suggest_level("light body, dark roast"), Some("dark"));
        assert_eq!(suggest_level("light roast or dark roast"), None);
        assert_eq!(suggest_level(""), None);
    }
}
