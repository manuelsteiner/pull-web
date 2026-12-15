//! Shots: the forms' shared fields. The history is `/brews`.

pub mod new;
pub mod shot_id;

use topcoat::{
    Result,
    context::Cx,
    router::page,
    view::{View, view},
};

use crate::ui::{guard, icon, tenths};

/// The list moved to `/brews` (Pull is its espresso filter); old links and
/// bookmarks keep working, with their query (bean, cursor, notices, undo).
#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    guard(cx).await?;
    let q = topcoat::router::request::uri(cx).query().unwrap_or("").to_owned();
    let mode = if q.split('&').any(|kv| kv.starts_with("mode=")) { String::new() } else { "mode=pull".to_owned() };
    let joined = [mode, q].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("&");
    let moved: Result<()> = Err(topcoat::router::error::see_other(format!("/brews?{joined}")).into());
    moved?;
    Ok(view! {})
}

/// "26.2 s · 39.8 g": time and yield, a missing yield left out. Ratio
/// and grind live on the shot's page.
pub fn shot_figures(s: &pull_store::Brew) -> String {
    match s.yield_dg {
        Some(y) => format!("{} s · {} g", tenths(s.duration_ds), tenths(y)),
        None => format!("{} s", tenths(s.duration_ds)),
    }
}

/// The grinder select, the same on Add a shot and Edit shot.
#[topcoat::view::component]
pub async fn grinder_field(cx: &Cx, grinders: Vec<pull_store::Grinder>, selected: Option<String>) -> Result<impl View> {
    Ok(view! {
        <div class="field">
            <label for="grinder_id">"Grinder"</label>
            <select class="pick" id="grinder_id" name="grinder_id">
                <option value="" selected=(selected.is_none())>"No grinder"</option>
                for g in &grinders {
                    <option value=(&g.id) selected=(selected.as_deref() == Some(g.id.as_str()))>(&g.name)</option>
                }
            </select>
            <span class="help">"The grind is the setting on this grinder. " <a href="/settings/grinders">"Grinders"</a></span>
        </div>
    })
}

/// The prep rows, the same on the shot and brew forms: the steps, then
/// empty rows to add more ("Add step" adds rows without a reload). Shots
/// offer the espresso tools (puck prep), filter brews the filter ones;
/// `both` counts for each.
#[topcoat::view::component]
pub async fn prep_fields(cx: &Cx, tools: Vec<pull_store::PrepTool>, steps: Vec<pull_store::PrepStep>, #[default] filter: bool) -> Result<impl View> {
    // The steps there are, and one empty row to add with (the script drops
    // it again when there are steps: "Add step" adds rows instead).
    let rows = steps.len() + 1;
    let prep_rows: Vec<(usize, Option<pull_store::PrepStep>)> = (0..rows).map(|i| (i, steps.get(i).cloned())).collect();
    // Tools offered: those in use, and a put-away one these steps still have.
    let in_steps = |t: &pull_store::PrepTool| steps.iter().any(|st| st.tool_id == t.id);
    let offered: Vec<pull_store::PrepTool> =
        tools.into_iter().filter(|t| (t.archived_at.is_none() && if filter { t.for_filter() } else { t.for_espresso() }) || in_steps(t)).collect();
    let (legend, empty, help) = if filter {
        ("Prep", "Add your papers, a rinse…", "In order. An empty setting takes the tool's usual one. The next brews with this brewer copy this prep. ")
    } else {
        ("Puck prep", "Add your distributor, WDT, tamp…", "In order. An empty setting takes the tool's usual one. The next shots copy this prep. ")
    };
    Ok(view! {
        <fieldset class="field prep-steps" aria-describedby="prep-help">
            <legend class="label">(legend)</legend>
            if offered.is_empty() {
                <span class="help">"No prep tools yet. " <a href="/settings/prep">(empty)</a></span>
            } else {
                <input type="hidden" name="prep_present" value="1">
                for (i, st) in &prep_rows {
                    <div class="prep-step">
                        <span class="n" aria-hidden="true">(i + 1) "."</span>
                        <label class="visually-hidden" for=(format!("prep-tool-{i}"))>(format!("Step {} tool", i + 1))</label>
                        <select class="pick" id=(format!("prep-tool-{i}")) name=(format!("prep_tool_{i}"))>
                            <option value="" data-native-only="" selected=(st.is_none())>(if st.is_some() { "Remove step" } else { "Choose a tool" })</option>
                            for t in &offered {
                                <option value=(&t.id) selected=(st.as_ref().is_some_and(|x| x.tool_id == t.id))>(&t.name)</option>
                            }
                        </select>
                        <input name=(format!("prep_setting_{i}")) maxlength="40" autocomplete="off" aria-label=(format!("Step {} setting", i + 1))
                            value=(st.as_ref().map(|x| x.setting.clone()).unwrap_or_default()) placeholder="Setting">
                        <button class="icon-btn small rm" type="button" data-rm-step="" hidden="" aria-label=(format!("Remove step {}", i + 1))>icon(name: "close")</button>
                    </div>
                }
                <button class="pill small add-step" type="button" data-add-step="" hidden="">icon(name: "plus") "Add step"</button>
                <span class="help" id="prep-help">(help) <a href="/settings/prep">"Prep tools"</a></span>
            }
        </fieldset>
    })
}

/// The coffee boiler, the same on Add a shot and Edit shot: empty = not set.
#[topcoat::view::component]
pub async fn machine_fields(cx: &Cx, current: Option<f64>, target: Option<f64>) -> Result<impl View> {
    let v = |c: Option<f64>| c.map(|c| format!("{c:.1}")).unwrap_or_default();
    Ok(view! {
        <fieldset class="field machine-fields" aria-describedby="boiler-help">
            <legend class="label">"Machine"</legend>
            <div class="field-row two">
                <div class="field">
                    <label for="boiler_c">"Boiler"</label>
                    <div class="with-unit"><input id="boiler_c" name="boiler_c" inputmode="decimal" value=(v(current)) placeholder="92.5" autocomplete="off"><span class="u">"°C"</span></div>
                </div>
                <div class="field">
                    <label for="boiler_target_c">"Boiler target"</label>
                    <div class="with-unit"><input id="boiler_target_c" name="boiler_target_c" inputmode="decimal" value=(v(target)) placeholder="93.0" autocomplete="off"><span class="u">"°C"</span></div>
                </div>
            </div>
            <span class="help" id="boiler-help">"The coffee boiler when the shot started."</span>
        </fieldset>
    })
}

/// The two boiler inputs: each empty or 0–150 °C, rounded to 0.1.
pub fn parse_boiler(current: &str, target: &str) -> std::result::Result<Option<pull_domain::shot::Boiler>, String> {
    let one = |s: &str, what: &str| -> std::result::Result<Option<f64>, String> {
        let s = s.trim().replace(',', ".");
        if s.is_empty() {
            return Ok(None);
        }
        let c: f64 = s.parse().map_err(|_| format!("{what}: '{s}' is not a number"))?;
        if !(0.0..=pull_domain::shot::BOILER_EDIT_MAX_C).contains(&c) {
            return Err(format!("{what} must be between 0 and 150 °C."));
        }
        Ok(Some((c * 10.0).round() / 10.0))
    };
    let (c, t) = (one(current, "Boiler")?, one(target, "Boiler target")?);
    Ok((c.is_some() || t.is_some()).then_some((c, t)))
}

/// The prep rows posted, in order; an empty setting is the tool's usual one.
/// `None` when the form showed no rows (no tools). Rows may be numbered with
/// gaps (a step removed, one added): their order is the numbers' order.
pub fn parse_prep(rest: &std::collections::HashMap<String, String>, tools: &[pull_store::PrepTool]) -> Option<Vec<pull_store::PrepEntry>> {
    if !rest.contains_key("prep_present") && !rest.keys().any(|k| k.starts_with("prep_tool_")) {
        return None;
    }
    let mut idx: Vec<usize> = rest.keys().filter_map(|k| k.strip_prefix("prep_tool_")?.parse().ok()).collect();
    idx.sort_unstable();
    Some(
        idx.into_iter()
            .filter_map(|i| {
                let tool = rest.get(&format!("prep_tool_{i}")).map(|t| t.trim()).filter(|t| !t.is_empty())?;
                let typed = rest.get(&format!("prep_setting_{i}")).map(|v| v.trim().to_owned()).unwrap_or_default();
                let setting = if typed.is_empty() { tools.iter().find(|t| t.id == tool).map(|t| t.setting.clone()).unwrap_or_default() } else { typed };
                Some(pull_store::PrepEntry { tool: tool.to_owned(), setting })
            })
            .collect(),
    )
}
