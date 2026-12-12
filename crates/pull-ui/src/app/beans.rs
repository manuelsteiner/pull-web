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
    pub aromatics: String,
    #[serde(default)]
    pub roast_level: String,
    #[serde(default)]
    pub rest_from: String,
    #[serde(default)]
    pub rest_to: String,
    /// "Use the default" pressed: drop the bag's own window.
    #[serde(default)]
    pub rest_default: String,
    #[serde(default)]
    pub frozen_on: String,
    #[serde(default)]
    pub thawed_on: String,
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
    /// The bag's own window, or None (both empty, or "Use the default").
    fn rest_window(&self) -> Result<Option<(i64, i64)>, String> {
        if self.rest_default == "1" {
            return Ok(None);
        }
        match (parse_int(&self.rest_from, "Rest from")?, parse_int(&self.rest_to, "Rest to")?) {
            (None, None) => Ok(None),
            (Some(f), Some(t)) => {
                pull_domain::roast::check_window(f, t).map_err(|e| e.0)?;
                Ok(Some((f, t)))
            }
            _ => Err("Enter both days of the resting window, or neither.".into()),
        }
    }

    /// Frozen on, thawed on (empty: still in the freezer); None when not frozen.
    fn freeze(&self) -> Result<Option<(String, Option<String>)>, String> {
        match (opt(&self.frozen_on), opt(&self.thawed_on)) {
            (None, None) => Ok(None),
            (None, Some(_)) => Err("Enter the day the bag went into the freezer too.".into()),
            (Some(f), t) => Ok(Some((f, t))),
        }
    }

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
            aromatics: Some(self.aromatics.clone()),
            roast_level: Some(opt(&self.roast_level)),
            rest_window: Some(self.rest_window()?),
            freeze: Some(self.freeze()?),
        })
    }
}

/// The flavour profile as one line, notes separated by commas.
#[topcoat::view::component]
pub async fn aromatics_field(cx: &topcoat::context::Cx, value: String) -> topcoat::Result<impl topcoat::view::View> {
    Ok(topcoat::view::view! {
        <div class="field">
            <label for="aromatics">"Flavour profile"</label>
            <input id="aromatics" name="aromatics" maxlength="600" autocapitalize="words" value=(&value) placeholder="Raspberry, Dark Chocolate, Panela">
            <span class="help">"The roaster's tasting notes, separated by commas."</span>
        </div>
    })
}

/// When the bag was in the freezer: those days don't count towards its
/// resting window.
#[topcoat::view::component]
pub async fn freeze_field(cx: &topcoat::context::Cx, frozen_on: Option<String>, thawed_on: Option<String>) -> topcoat::Result<impl topcoat::view::View> {
    Ok(topcoat::view::view! {
        <div class="field-row">
            <div class="field">
                <label for="frozen_on">"Frozen"</label>
                crate::dates::date_input(id: "frozen_on", name: "frozen_on", value: frozen_on.clone(), unset: "Not frozen")
            </div>
            <div class="field">
                <label for="thawed_on">"Thawed"</label>
                crate::dates::date_input(id: "thawed_on", name: "thawed_on", value: thawed_on.clone(), unset: "Still frozen", needs: Some("frozen_on"), needs_set: frozen_on.is_some())
            </div>
        </div>
        <span class="help">"Days in the freezer don't count towards the resting window. Leave Thawed empty while the bag is still frozen: it stays off the hub until then."</span>
    })
}

/// The roast degree select and the bag's own resting window next to it;
/// `hint` is a degree the bag's words name, offered but not set.
#[topcoat::view::component]
pub async fn roast_field(
    cx: &topcoat::context::Cx,
    current: Option<String>,
    hint: Option<&'static str>,
    own: Option<(i64, i64)>,
    windows: pull_domain::roast::Windows,
) -> topcoat::Result<impl topcoat::view::View> {
    let hint_label = hint.and_then(pull_domain::roast::level_label).map(str::to_lowercase);
    let defaults = pull_domain::roast::LEVELS
        .iter()
        .filter_map(|(k, l)| windows.get(k).map(|(f, t)| format!("{l} {f}–{t}")))
        .collect::<Vec<_>>()
        .join(", ");
    let placeholder = current.as_deref().and_then(|l| windows.get(l));
    Ok(topcoat::view::view! {
        <div class="field-row two stack-phone">
            <div class="field">
                <label for="roast_level">"Roast"</label>
                <select id="roast_level" name="roast_level">
                    <option value="" selected=(current.is_none())>"Not set"</option>
                    for (k, l) in pull_domain::roast::LEVELS {
                        <option value=(k) selected=(current.as_deref() == Some(k))>(l)</option>
                    }
                </select>
            </div>
            <fieldset class="field rest-window">
                <legend class="label">"Resting window"</legend>
                <div class="rest-days">
                    <input class="num-short" name="rest_from" inputmode="numeric" aria-label="From day" value=(own.map(|w| w.0.to_string()).unwrap_or_default()) placeholder=(placeholder.map(|w| w.0.to_string()).unwrap_or_default())>
                    <span aria-hidden="true">"–"</span>
                    <input class="num-short" name="rest_to" inputmode="numeric" aria-label="To day" value=(own.map(|w| w.1.to_string()).unwrap_or_default()) placeholder=(placeholder.map(|w| w.1.to_string()).unwrap_or_default())>
                    <span class="u">"days"</span>
                </div>
            </fieldset>
        </div>
        <span class="help roast-help">
            if let Some(h) = &hint_label { "The description says " (h) " roast; pick it if that's right. " }
            "Days off roast for espresso. Empty uses the roast's window from Settings (" (&defaults) " days)."
        </span>
        if own.is_some() {
            <label class="check rest-default"><input type="checkbox" name="rest_default" value="1"> "Use the default"</label>
        }
    })
}
