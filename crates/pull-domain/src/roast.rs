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
//! These are the defaults; the owner can change each degree's window in
//! Settings (the `rest_windows` setting) and give a bag its own. The window
//! is a starting point (density, size and processing move it), so it is only
//! shown when a bag has a degree or its own window.

/// Stored values and how they read.
pub const LEVELS: [(&str, &str); 3] = [("light", "Light"), ("medium", "Medium"), ("dark", "Dark")];

pub fn is_level(s: &str) -> bool {
    LEVELS.iter().any(|(k, _)| *k == s)
}

pub fn level_label(s: &str) -> Option<&'static str> {
    LEVELS.iter().find(|(k, _)| *k == s).map(|(_, l)| *l)
}

/// The researched windows: days after roasting the espresso window opens
/// and closes (inclusive), per degree.
pub const DEFAULT_WINDOWS: [(&str, i64, i64); 3] = [("light", 10, 21), ("medium", 7, 14), ("dark", 3, 10)];

/// The longest window end accepted, in days.
pub const MAX_DAYS: i64 = 365;

/// A window: whole days, `0 <= from <= to <= 365`.
pub fn check_window(from: i64, to: i64) -> Result<(), crate::Invalid> {
    if from < 0 || to < from || to > MAX_DAYS {
        return Err(crate::Invalid::new("A resting window is whole days: from 0 or more, to at least from, at most 365."));
    }
    Ok(())
}

/// Each degree's window, as set in Settings (the defaults until changed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows(pub [(i64, i64); 3]);

impl Default for Windows {
    fn default() -> Self {
        Windows(DEFAULT_WINDOWS.map(|(_, f, t)| (f, t)))
    }
}

impl Windows {
    pub fn get(&self, level: &str) -> Option<(i64, i64)> {
        LEVELS.iter().position(|(k, _)| *k == level).map(|i| self.0[i])
    }

    pub fn set(&mut self, level: &str, w: (i64, i64)) {
        if let Some(i) = LEVELS.iter().position(|(k, _)| *k == level) {
            self.0[i] = w;
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Windows::default()
    }

    /// `{"light": [10, 21], …}`; anything unreadable falls back to that
    /// degree's default.
    pub fn parse(json: &str) -> Windows {
        let mut w = Windows::default();
        if let Ok(serde_json::Value::Object(m)) = serde_json::from_str::<serde_json::Value>(json) {
            for (k, _) in LEVELS {
                if let Some([f, t]) = m.get(k).and_then(|v| serde_json::from_value::<[i64; 2]>(v.clone()).ok())
                    && check_window(f, t).is_ok()
                {
                    w.set(k, (f, t));
                }
            }
        }
        w
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::Value::Object(LEVELS.iter().zip(self.0).map(|((k, _), (f, t))| ((*k).to_owned(), serde_json::json!([f, t]))).collect())
    }
}

/// The window a bag uses: its own, else its degree's from Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RestWindow {
    pub from: i64,
    pub to: i64,
    /// The bag's own window, not its degree's.
    pub own: bool,
}

pub fn effective(own: Option<(i64, i64)>, level: Option<&str>, windows: &Windows) -> Option<RestWindow> {
    if let Some((from, to)) = own {
        return Some(RestWindow { from, to, own: true });
    }
    let (from, to) = windows.get(level?)?;
    Some(RestWindow { from, to, own: false })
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
pub fn rest(w: RestWindow, days: i64) -> Rest {
    let (from, to) = (w.from, w.to);
    if days < from {
        Rest::Resting { ready_in: from - days }
    } else if days <= to {
        Rest::Window { days_left: to - days }
    } else {
        Rest::Past { days: days - to }
    }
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
        let d = Windows::default();
        let lvl = |l: &str| effective(None, Some(l), &d).unwrap();
        assert_eq!(rest(lvl("light"), 7), Rest::Resting { ready_in: 3 });
        assert_eq!(rest(lvl("light"), 10), Rest::Window { days_left: 11 });
        assert_eq!(rest(lvl("medium"), 14), Rest::Window { days_left: 0 });
        assert_eq!(rest(lvl("dark"), 12), Rest::Past { days: 2 });
        assert_eq!(effective(None, Some(""), &d), None);
        assert_eq!(effective(None, None, &d), None);
        assert_eq!(rest(lvl("light"), 7).label(), "Resting, ready in 3 days");
        assert_eq!(rest(lvl("medium"), 13).label(), "In its window, 1 day left");
        assert_eq!(rest(lvl("dark"), 30).label(), "Past its best");
        // A bag's own window wins, with or without a degree.
        assert_eq!(effective(Some((9, 20)), Some("medium"), &d), Some(RestWindow { from: 9, to: 20, own: true }));
        assert_eq!(effective(Some((9, 20)), None, &d).map(|w| w.own), Some(true));
        // Settings: parsed; bad values fall back per degree.
        let w = Windows::parse(r#"{"light": [12, 28], "medium": [9, 3], "dark": "x"}"#);
        assert_eq!((w.get("light"), w.get("medium"), w.get("dark")), (Some((12, 28)), Some((7, 14)), Some((3, 10))));
        assert_eq!(Windows::parse(&w.to_json().to_string()), w);
        assert!(check_window(0, 0).is_ok() && check_window(5, 4).is_err() && check_window(-1, 3).is_err() && check_window(1, 400).is_err());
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
