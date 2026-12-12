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
    pub country: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub farm: String,
    #[serde(default)]
    pub farmer: String,
    #[serde(default)]
    pub variety: String,
    #[serde(default)]
    pub processing: String,
    #[serde(default)]
    pub elevation: String,
    #[serde(default)]
    pub roasting_type: String,
    /// The Decaf box: "1" when ticked, missing otherwise.
    #[serde(default)]
    pub decaffeinated: String,
    /// "0" or missing: not rated.
    #[serde(default)]
    pub rating: String,
    #[serde(default)]
    pub price: String,
    #[serde(default)]
    pub cup_score: String,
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
            country: Some(self.country.trim().to_owned()),
            region: Some(self.region.trim().to_owned()),
            farm: Some(self.farm.trim().to_owned()),
            farmer: Some(self.farmer.trim().to_owned()),
            variety: Some(self.variety.trim().to_owned()),
            processing: Some(self.processing.trim().to_owned()),
            elevation: Some(self.elevation.trim().to_owned()),
            roasting_type: Some(opt(&self.roasting_type)),
            decaffeinated: Some(self.decaffeinated == "1"),
            rating: Some(self.rating.trim().parse::<i64>().ok().filter(|r| *r > 0)),
            price_ct: Some(pull_domain::bean::parse_cents(&self.price).map_err(|e| e.0)?),
            cup_score_d: Some(pull_domain::bean::parse_tenths(&self.cup_score).map_err(|e| e.0)?),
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

/// Where the coffee comes from, and the short line under the name that
/// falls back to "country, process" (pull.js keeps the hub preview and the
/// line's placeholder in step).
#[topcoat::view::component]
pub async fn origin_fields(cx: &topcoat::context::Cx, row: Option<pull_store::BeanRow>) -> topcoat::Result<impl topcoat::view::View> {
    let v = |k: &str| row.as_ref().map(|r| r.detail(k).to_owned()).unwrap_or_default();
    let own = row.as_ref().map(|r| r.origin.clone()).unwrap_or_default();
    let auto = row.as_ref().map(|r| pull_domain::bean::origin_line("", &r.country, &r.processing)).filter(|a| !a.is_empty());
    let (country, region, farm, farmer, variety, processing, elevation) = (v("country"), v("region"), v("farm"), v("farmer"), v("variety"), v("processing"), v("elevation"));
    Ok(topcoat::view::view! {
        <div class="field-row two stack-phone">
            <div class="field">
                <label for="country">"Country"</label>
                <input id="country" name="country" maxlength="80" value=(&country) placeholder="Ethiopia" data-origin-part="">
            </div>
            <div class="field">
                <label for="region">"Region"</label>
                <input id="region" name="region" maxlength="80" value=(&region) placeholder="Guji">
            </div>
        </div>
        <div class="field-row two stack-phone">
            <div class="field">
                <label for="farm">"Farm"</label>
                <input id="farm" name="farm" maxlength="80" value=(&farm)>
            </div>
            <div class="field">
                <label for="farmer">"Producer"</label>
                <input id="farmer" name="farmer" maxlength="120" value=(&farmer)>
            </div>
        </div>
        <div class="field-row two stack-phone">
            <div class="field">
                <label for="variety">"Variety"</label>
                <input id="variety" name="variety" maxlength="80" value=(&variety) placeholder="Heirloom">
            </div>
            <div class="field">
                <label for="processing">"Process"</label>
                <input id="processing" name="processing" maxlength="80" value=(&processing) placeholder="Natural" data-origin-part="">
            </div>
        </div>
        <div class="field-row two stack-phone">
            <div class="field">
                <label for="elevation">"Elevation"</label>
                <input id="elevation" name="elevation" maxlength="40" value=(&elevation) placeholder="1,900–2,100 m">
            </div>
            <div class="field">
                <label for="origin">"Origin line"</label>
                <input id="origin" name="origin" maxlength="120" value=(&own) placeholder=(auto.clone().unwrap_or_else(|| "Ethiopia, natural".into())) data-preview="origin">
            </div>
        </div>
        <span class="help">"The origin line sits under the name, on the hub too (about 26 characters fit). Left empty, it's country and process."</span>
    })
}

/// What the bag was roasted for, and whether it's decaf.
#[topcoat::view::component]
pub async fn roast_type_field(cx: &topcoat::context::Cx, current: Option<String>, decaf: bool) -> topcoat::Result<impl topcoat::view::View> {
    Ok(topcoat::view::view! {
        <div class="field-row two">
            <div class="field">
                <label for="roasting_type">"Roast type"</label>
                <select id="roasting_type" name="roasting_type">
                    <option value="" selected=(current.is_none())>"Not set"</option>
                    for (k, l) in pull_domain::bean::ROASTING_TYPES {
                        <option value=(k) selected=(current.as_deref() == Some(k))>(l)</option>
                    }
                </select>
            </div>
            <div class="field">
                <span class="label">"Caffeine"</span>
                <label class="check field-check"><input type="checkbox" name="decaffeinated" value="1" checked=(decaf)> "Decaf"</label>
            </div>
        </div>
    })
}

/// What the bag cost and the roaster's cup score.
#[topcoat::view::component]
pub async fn price_field(cx: &topcoat::context::Cx, price_ct: Option<i64>, cup_score_d: Option<i64>) -> topcoat::Result<impl topcoat::view::View> {
    Ok(topcoat::view::view! {
        <div class="field-row two">
            <div class="field">
                <label for="price">"Price"</label>
                <div class="with-unit"><input id="price" name="price" inputmode="decimal" value=(price_ct.map(pull_domain::bean::cents).unwrap_or_default()) placeholder="19.90"><span class="u">"€"</span></div>
            </div>
            <div class="field">
                <label for="cup_score">"Cup score"</label>
                <div class="with-unit"><input id="cup_score" name="cup_score" inputmode="decimal" value=(cup_score_d.map(pull_domain::bean::score).unwrap_or_default()) placeholder="86"><span class="u">"points"</span></div>
            </div>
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
