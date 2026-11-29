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
    #[serde(default)]
    pub roast_level: String,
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
            roast_level: Some(opt(&self.roast_level)),
        })
    }
}

/// The roast degree select; `hint` is a degree the bag's words name, offered
/// but not set.
#[topcoat::view::component]
pub async fn roast_field(cx: &topcoat::context::Cx, current: Option<String>, hint: Option<&'static str>) -> topcoat::Result<impl topcoat::view::View> {
    let hint_label = hint.and_then(pull_domain::roast::level_label).map(str::to_lowercase);
    Ok(topcoat::view::view! {
        <div class="field">
            <label for="roast_level">"Roast"</label>
            <select id="roast_level" name="roast_level">
                <option value="" selected=(current.is_none())>"Not set"</option>
                for (k, l) in pull_domain::roast::LEVELS {
                    <option value=(k) selected=(current.as_deref() == Some(k))>(l)</option>
                }
            </select>
            <span class="help">
                if let Some(h) = &hint_label { "The description says " (h) " roast; pick it if that's right. " }
                "Sets the resting window for espresso; leave it unset to show none."
            </span>
        </div>
    })
}
