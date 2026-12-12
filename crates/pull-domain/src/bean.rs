//! A bag's details beyond what the hub needs, named after Beanconqueror's
//! where they overlap: origin details (`bean_information`), roast type
//! (`bean_roasting_type`), `decaffeinated`, `rating`, `cost` and
//! `cupping_points`.

use crate::Invalid;

/// Origin details: the form field, its label, and its longest length.
pub const DETAILS: [(&str, &str, usize); 7] = [
    ("country", "Country", 80),
    ("region", "Region", 80),
    ("farm", "Farm", 80),
    ("farmer", "Producer", 120),
    ("variety", "Variety", 80),
    ("processing", "Process", 80),
    ("elevation", "Elevation", 40),
];

/// What a bag was roasted for: Beanconqueror's roasting types.
pub const ROASTING_TYPES: [(&str, &str); 3] = [("espresso", "Espresso"), ("filter", "Filter"), ("omni", "Omni")];

pub fn is_roasting_type(t: &str) -> bool {
    ROASTING_TYPES.iter().any(|(k, _)| *k == t)
}

pub fn roasting_type_label(t: &str) -> Option<&'static str> {
    ROASTING_TYPES.iter().find(|(k, _)| *k == t).map(|(_, l)| *l)
}

/// The short line under the name (the hub's second line): the bag's own,
/// else country and process.
pub fn origin_line(own: &str, country: &str, processing: &str) -> String {
    if !own.trim().is_empty() {
        return own.trim().to_owned();
    }
    [country.trim(), processing.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ")
}

pub fn check_detail(field: &str, v: &str) -> Result<(), Invalid> {
    let Some((_, label, max)) = DETAILS.iter().find(|(k, _, _)| *k == field) else { return Ok(()) };
    if v.chars().count() > *max {
        return Err(Invalid::new(format!("{} must be at most {max} characters", label.to_lowercase())));
    }
    Ok(())
}

/// A bag's rating: whole drops 1–5, as a shot's.
pub fn check_rating(r: i64) -> Result<(), Invalid> {
    if (1..=5).contains(&r) { Ok(()) } else { Err(Invalid::new("rating must be 1 to 5")) }
}

/// Price in cents: 0 to 10 000.00.
pub fn check_price(ct: i64) -> Result<(), Invalid> {
    if (0..=1_000_000).contains(&ct) { Ok(()) } else { Err(Invalid::new("price must be 0 to 10000")) }
}

/// Cup score in tenths of a point: 0 to 100.0.
pub fn check_cup_score(d: i64) -> Result<(), Invalid> {
    if (0..=1000).contains(&d) { Ok(()) } else { Err(Invalid::new("cup score must be 0 to 100")) }
}

/// "19.90", "19,9" or "20" → cents; empty → None.
pub fn parse_cents(s: &str) -> Result<Option<i64>, Invalid> {
    parse_scaled(s, 100).map_err(|_| Invalid::new(format!("'{}' is not a price", s.trim())))
}

/// "86.5" or "86,5" → tenths; empty → None.
pub fn parse_tenths(s: &str) -> Result<Option<i64>, Invalid> {
    parse_scaled(s, 10).map_err(|_| Invalid::new(format!("'{}' is not a score", s.trim())))
}

fn parse_scaled(s: &str, scale: i64) -> Result<Option<i64>, ()> {
    let s = s.trim().trim_start_matches('€').trim_end_matches('€').trim().replace(',', ".");
    if s.is_empty() {
        return Ok(None);
    }
    let v: f64 = s.parse().map_err(|_| ())?;
    if !v.is_finite() || v < 0.0 {
        return Err(());
    }
    Ok(Some((v * scale as f64).round() as i64))
}

/// 1990 → "19.90".
pub fn cents(ct: i64) -> String {
    format!("{}.{:02}", ct / 100, ct % 100)
}

/// 865 → "86.5", 860 → "86".
pub fn score(d: i64) -> String {
    if d % 10 == 0 { (d / 10).to_string() } else { format!("{}.{}", d / 10, d % 10) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_line_falls_back_to_country_and_process() {
        assert_eq!(origin_line("Colombia, fermented", "Colombia", "Fermentation"), "Colombia, fermented");
        assert_eq!(origin_line(" ", "Ethiopia", "Natural"), "Ethiopia, Natural");
        assert_eq!(origin_line("", "", "Washed"), "Washed");
        assert_eq!(origin_line("", "", ""), "");
    }

    #[test]
    fn numbers() {
        assert_eq!(parse_cents("19,9").unwrap(), Some(1990));
        assert_eq!(parse_cents("€ 23.90").unwrap(), Some(2390));
        assert_eq!(parse_cents("").unwrap(), None);
        assert!(parse_cents("abc").is_err());
        assert!(parse_cents("-1").is_err());
        assert_eq!(parse_tenths("86.5").unwrap(), Some(865));
        assert_eq!(cents(2390), "23.90");
        assert_eq!(cents(5), "0.05");
        assert_eq!(score(860), "86");
        assert_eq!(score(865), "86.5");
    }

    #[test]
    fn limits() {
        assert!(check_detail("elevation", &"x".repeat(41)).is_err());
        assert!(check_detail("farmer", &"x".repeat(120)).is_ok());
        assert!(check_rating(0).is_err());
        assert!(check_rating(5).is_ok());
        assert!(is_roasting_type("omni") && !is_roasting_type("turkish"));
    }
}
