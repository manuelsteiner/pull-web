pub mod bean_id;
pub mod new;

use pull_store::BeanInput;
use serde::Deserialize;

/// The bean form as posted. Empty fields clear optional values.
#[derive(Deserialize, Default)]
pub struct BeanForm {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub origin: String,
    #[serde(default)]
    pub roaster: String,
    #[serde(default)]
    pub target_g: String,
    #[serde(default)]
    pub dose_g: String,
    #[serde(default)]
    pub roast_date: String,
    #[serde(default)]
    pub bag_g: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub note: String,
}

fn opt(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

/// "18.5" or "18,5" grams → 185 tenths.
pub fn parse_tenths(s: &str) -> Result<Option<i64>, String> {
    let s = s.trim().replace(',', ".");
    if s.is_empty() {
        return Ok(None);
    }
    let v: f64 = s.parse().map_err(|_| format!("'{s}' is not a number"))?;
    Ok(Some((v * 10.0).round() as i64))
}

fn parse_int(s: &str, what: &str) -> Result<Option<i64>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.parse().map(Some).map_err(|_| format!("{what} must be a whole number"))
}

impl BeanForm {
    pub fn input(&self) -> Result<BeanInput, String> {
        Ok(BeanInput {
            name: Some(self.name.trim().to_owned()),
            origin: Some(self.origin.trim().to_owned()),
            roaster: Some(self.roaster.trim().to_owned()),
            target_g: parse_int(&self.target_g, "Target")?,
            dose_dg: Some(parse_tenths(&self.dose_g)?),
            roast_date: Some(opt(&self.roast_date)),
            bag_g: Some(parse_int(&self.bag_g, "Bag size")?),
            url: Some(opt(&self.url)),
            note: Some(self.note.trim().to_owned()),
        })
    }
}
