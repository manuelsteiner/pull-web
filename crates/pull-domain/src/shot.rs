//! How a shot started (`Source`) and ended (`Ended`), the old hub field
//! (`StoppedBy`) and its mapping, and ratings.

use serde::{Deserialize, Serialize};

use crate::Invalid;

/// Who started the shot, which is also who saved it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Paddle,
    Hub,
    Phone,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Paddle => "paddle",
            Source::Hub => "hub",
            Source::Phone => "phone",
        }
    }

    pub fn parse(s: &str) -> Option<Source> {
        match s {
            "paddle" => Some(Source::Paddle),
            "hub" => Some(Source::Hub),
            "phone" => Some(Source::Phone),
            _ => None,
        }
    }
}

/// How the shot ended. `Auto`: the ShotStopper ended the run (weight, lost
/// scale or its 50 s limit look the same over BLE). `Manual`: a person ended it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ended {
    Auto,
    Manual,
}

impl Ended {
    pub fn as_str(self) -> &'static str {
        match self {
            Ended::Auto => "auto",
            Ended::Manual => "manual",
        }
    }

    pub fn parse(s: &str) -> Option<Ended> {
        match s {
            "auto" => Some(Ended::Auto),
            "manual" => Some(Ended::Manual),
            _ => None,
        }
    }
}

/// The hub's field before `source` + `ended` (still accepted for good).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoppedBy {
    Stopper,
    Paddle,
    Hub,
}

impl StoppedBy {
    pub fn parse(s: &str) -> Option<StoppedBy> {
        match s {
            "stopper" => Some(StoppedBy::Stopper),
            "paddle" => Some(StoppedBy::Paddle),
            "hub" => Some(StoppedBy::Hub),
            _ => None,
        }
    }

    /// The mapping in docs/data-model.md: `stopper` can be a paddle shot that
    /// latched or a hub start stopped at the weight, so its source is unknown.
    pub fn map(self) -> (Option<Source>, Ended) {
        match self {
            StoppedBy::Stopper => (None, Ended::Auto),
            StoppedBy::Paddle => (Some(Source::Paddle), Ended::Manual),
            StoppedBy::Hub => (Some(Source::Hub), Ended::Manual),
        }
    }
}

/// How a hub upload said it started and ended: the new fields win, the old
/// one is mapped. Either form is required.
pub fn hub_source_ended(
    source: Option<&str>,
    ended: Option<&str>,
    stopped_by: Option<&str>,
) -> Result<(Option<Source>, Ended), Invalid> {
    let old = match stopped_by {
        Some(s) => Some(StoppedBy::parse(s).ok_or_else(|| Invalid::new("stopped_by must be 'stopper', 'paddle' or 'hub'."))?),
        None => None,
    };
    let source = match source {
        Some(s) => match Source::parse(s) {
            Some(Source::Phone) | None => return Err(Invalid::new("source must be 'paddle' or 'hub'.")),
            Some(src) => Some(src),
        },
        None => None,
    };
    let ended = match ended {
        Some(e) => Some(Ended::parse(e).ok_or_else(|| Invalid::new("ended must be 'auto' or 'manual'."))?),
        None => None,
    };
    match (source, ended, old) {
        (_, Some(e), _) => Ok((source.or(old.and_then(|o| o.map().0)), e)),
        (_, None, Some(o)) => {
            let (s, e) = o.map();
            Ok((source.or(s), e))
        }
        (_, None, None) => Err(Invalid::new("ended (or the older stopped_by) is required.")),
    }
}

/// A rating: whole drops, 1 to 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating(u8);

impl Rating {
    pub fn new(v: i64) -> Result<Rating, Invalid> {
        if (1..=5).contains(&v) {
            Ok(Rating(v as u8))
        } else {
            Err(Invalid::new("rating must be a whole number from 1 to 5"))
        }
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_hub_field_maps() {
        assert_eq!(hub_source_ended(None, None, Some("stopper")), Ok((None, Ended::Auto)));
        assert_eq!(hub_source_ended(None, None, Some("paddle")), Ok((Some(Source::Paddle), Ended::Manual)));
        assert_eq!(hub_source_ended(None, None, Some("hub")), Ok((Some(Source::Hub), Ended::Manual)));
        assert!(hub_source_ended(None, None, Some("hand")).is_err());
        assert!(hub_source_ended(None, None, None).is_err());
    }

    #[test]
    fn new_fields_win() {
        assert_eq!(hub_source_ended(Some("hub"), Some("auto"), Some("stopper")), Ok((Some(Source::Hub), Ended::Auto)));
        assert_eq!(hub_source_ended(Some("paddle"), Some("manual"), None), Ok((Some(Source::Paddle), Ended::Manual)));
        assert!(hub_source_ended(Some("phone"), Some("auto"), None).is_err());
        assert!(hub_source_ended(Some("hub"), Some("target"), None).is_err());
        // An invalid old value is refused even next to the new fields.
        assert!(hub_source_ended(Some("hub"), Some("auto"), Some("hand")).is_err());
    }

    #[test]
    fn ratings_are_whole_drops() {
        assert!(Rating::new(0).is_err());
        assert!(Rating::new(6).is_err());
        assert_eq!(Rating::new(4).unwrap().get(), 4);
    }
}

/// `pre_brew` from a shot body: `{"in": 1.5, "out": 3.0}` seconds (pump on,
/// then the pause) → `(15, 30)` in 0.1 s. Absent or null: `None`. Each part
/// 0–60 s; `Err(why)` when present but unusable.
pub fn pre_brew(v: Option<&serde_json::Value>) -> Result<Option<(i64, i64)>, String> {
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(None) };
    let part = |k: &str| -> Result<i64, String> {
        let s = v.get(k).and_then(serde_json::Value::as_f64).ok_or_else(|| format!("pre_brew.{k} is not a number"))?;
        if !(0.0..=60.0).contains(&s) {
            return Err(format!("pre_brew.{k} is outside 0–60 s"));
        }
        Ok((s * 10.0).round() as i64)
    };
    Ok(Some((part("in")?, part("out")?)))
}

#[cfg(test)]
mod pre_brew_tests {
    use serde_json::json;

    #[test]
    fn reads_pre_brew() {
        assert_eq!(super::pre_brew(Some(&json!({"in": 1.5, "out": 3.0}))), Ok(Some((15, 30))));
        assert_eq!(super::pre_brew(None), Ok(None));
        assert_eq!(super::pre_brew(Some(&json!(null))), Ok(None));
        for bad in [json!({"in": 1.5}), json!({"in": -1, "out": 2}), json!({"in": "1", "out": 2}), json!(3), json!({"in": 1, "out": 99})] {
            assert!(super::pre_brew(Some(&bad)).is_err(), "{bad}");
        }
    }
}

/// `boiler` from a shot body: `{"current": 92.5, "target": 93.0}` °C, either
/// part may be absent or null. Absent or null: `None`. Each 0–200 °C.
/// `(current, target)` °C, either may be unknown.
pub type Boiler = (Option<f64>, Option<f64>);

pub fn boiler(v: Option<&serde_json::Value>) -> Result<Option<Boiler>, String> {
    boiler_upto(v, 200.0)
}

/// The most an edited boiler part may be, °C.
pub const BOILER_EDIT_MAX_C: f64 = 150.0;

/// `boiler` in an edit or a shot typed in (`PATCH /api/v1/shots/{id}`,
/// manual shots, MCP): the same shape, each part 0–150 °C. `null`, `{}` or
/// both parts missing/null: `None` (both cleared).
pub fn boiler_edit(v: Option<&serde_json::Value>) -> Result<Option<Boiler>, String> {
    boiler_upto(v, BOILER_EDIT_MAX_C)
}

fn boiler_upto(v: Option<&serde_json::Value>, max: f64) -> Result<Option<Boiler>, String> {
    let Some(v) = v.filter(|v| !v.is_null()) else { return Ok(None) };
    let o = v.as_object().ok_or("boiler must be an object like {\"current\": 92.5, \"target\": 93.0}")?;
    let part = |k: &str| -> Result<Option<f64>, String> {
        match o.get(k) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(x) => {
                let c = x.as_f64().ok_or_else(|| format!("boiler.{k} must be a number of °C"))?;
                if !(0.0..=max).contains(&c) {
                    return Err(format!("boiler.{k} must be between 0 and {max:.0} °C"));
                }
                Ok(Some((c * 10.0).round() / 10.0))
            }
        }
    };
    let (c, t) = (part("current")?, part("target")?);
    Ok((c.is_some() || t.is_some()).then_some((c, t)))
}

#[cfg(test)]
mod boiler_tests {
    use serde_json::json;

    #[test]
    fn reads_boiler() {
        assert_eq!(super::boiler(Some(&json!({"current": 92.5, "target": 93.0}))), Ok(Some((Some(92.5), Some(93.0)))));
        assert_eq!(super::boiler(Some(&json!({"current": 92.54}))), Ok(Some((Some(92.5), None))));
        assert_eq!(super::boiler(None), Ok(None));
        assert_eq!(super::boiler(Some(&json!({}))), Ok(None));
        for bad in [json!(92.5), json!({"current": "92"}), json!({"target": 300})] {
            assert!(super::boiler(Some(&bad)).is_err(), "{bad}");
        }
        assert_eq!(super::boiler(Some(&json!({"current": 170}))), Ok(Some((Some(170.0), None))));
        assert!(super::boiler_edit(Some(&json!({"current": 170}))).is_err());
        assert_eq!(super::boiler_edit(Some(&json!({"current": 92.46, "target": null}))), Ok(Some((Some(92.5), None))));
        assert_eq!(super::boiler_edit(Some(&json!(null))), Ok(None));
        for bad in [json!({"current": -1}), json!({"target": "93"}), json!([92])] {
            assert!(super::boiler_edit(Some(&bad)).is_err(), "{bad}");
        }
    }
}
