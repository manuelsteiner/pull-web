//! Per-bag stats for the bean page: a summary, the days off roast, and the
//! previous bag of the same coffee to compare with.

use pull_store::{Bean, Brew, ShotQuery};

use crate::{Pull, Result};

/// Means over a set of shots (ratings over the rated ones only).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub shots: usize,
    pub time_s: Option<f64>,
    pub ratio: Option<f64>,
    pub rating: Option<f64>,
    pub rated: usize,
    /// Lowest and highest grind setting that parses as a number.
    pub grind: Option<(f64, f64)>,
}

fn mean(v: impl Iterator<Item = f64>) -> Option<f64> {
    let (n, s) = v.fold((0usize, 0.0), |(n, s), x| (n + 1, s + x));
    (n > 0).then(|| s / n as f64)
}

pub fn grind_number(g: &str) -> Option<f64> {
    g.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn summarize(shots: &[Brew]) -> Summary {
    let grinds: Vec<f64> = shots.iter().filter_map(|s| grind_number(&s.grind)).collect();
    Summary {
        shots: shots.len(),
        time_s: mean(shots.iter().map(|s| s.duration_ds as f64 / 10.0)),
        ratio: mean(shots.iter().filter_map(|s| match (s.yield_dg, s.dose_dg) {
            (Some(y), Some(d)) if d > 0 => Some(y as f64 / d as f64),
            _ => None,
        })),
        rating: mean(shots.iter().filter_map(|s| s.rating.map(|r| r as f64))),
        rated: shots.iter().filter(|s| s.rating.is_some()).count(),
        grind: (!grinds.is_empty()).then(|| (grinds.iter().cloned().fold(f64::MAX, f64::min), grinds.iter().cloned().fold(f64::MIN, f64::max))),
    }
}

/// One row per day off roast that has shots.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub days_off_roast: i64,
    pub summary: Summary,
    pub flow: FlowSummary,
}

#[derive(Debug, Clone)]
pub struct BeanStats {
    /// All of the bag's shots, newest first.
    pub shots: Vec<Brew>,
    pub summary: Summary,
    /// Over the bag's shots with a weight curve.
    pub flow: FlowSummary,
    pub days: Vec<Day>,
    /// The previous bag of the same coffee (same name and roaster) and its summaries.
    pub previous: Option<(Bean, Summary, FlowSummary)>,
}

impl Pull {
    pub async fn bean_stats(&self, bean: &Bean, tz: &pull_domain::tz::Tz) -> Result<BeanStats> {
        let shots = self.shots(&ShotQuery { bean_id: Some(bean.row.id.clone()), before: None, limit: 2000 }).await?;
        let facts: std::collections::HashMap<String, pull_store::CurveFacts> = self.store().curve_facts().await?.into_iter().map(|f| (f.shot_id.clone(), f)).collect();
        let mut days: Vec<Day> = Vec::new();
        if let Some(rd) = bean.row.roast_date.as_deref() {
            let mut by: std::collections::BTreeMap<i64, Vec<Brew>> = Default::default();
            for s in &shots {
                if let Some(d) = pull_domain::rules::days_off_roast(rd, tz.day(s.when())) {
                    by.entry(d).or_default().push(s.clone());
                }
            }
            days = by.into_iter().map(|(d, v)| Day { days_off_roast: d, summary: summarize(&v), flow: flow_summary(&v, &facts) }).collect();
        }
        let previous = match self.store().previous_bag(&bean.row.id).await? {
            Some(prev) => {
                let ps = self.shots(&ShotQuery { bean_id: Some(prev.row.id.clone()), before: None, limit: 2000 }).await?;
                (!ps.is_empty()).then(|| (prev, summarize(&ps), flow_summary(&ps, &facts)))
            }
            None => None,
        };
        Ok(BeanStats { summary: summarize(&shots), flow: flow_summary(&shots, &facts), shots, days, previous })
    }
}

/// Shots counted per week, or per month over long ranges.
#[derive(Debug, Clone, PartialEq)]
pub struct Period {
    /// First day of the week (Monday) or month.
    pub start_day: i64,
    pub shots: usize,
}

/// Means over the weight curves of a set of shots.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlowSummary {
    pub curves: usize,
    pub first_drops_s: Option<f64>,
    /// From the first drops to the stop (the shot's time minus first drops).
    pub drops_to_stop_s: Option<f64>,
    pub mean_flow: Option<f64>,
    pub peak_flow: Option<f64>,
}

fn flow_summary(shots: &[Brew], facts: &std::collections::HashMap<String, pull_store::CurveFacts>) -> FlowSummary {
    let with: Vec<(&Brew, &pull_store::CurveFacts)> = shots.iter().filter_map(|s| facts.get(&s.id).map(|c| (s, c))).collect();
    let f: Vec<&pull_store::CurveFacts> = with.iter().map(|(_, c)| *c).collect();
    FlowSummary {
        curves: f.len(),
        first_drops_s: mean(f.iter().filter_map(|c| c.first_drops_ds.map(|d| d as f64 / 10.0))),
        drops_to_stop_s: mean(with.iter().filter_map(|(s, c)| c.first_drops_ds.filter(|d| s.duration_ds > *d).map(|d| (s.duration_ds - d) as f64 / 10.0))),
        mean_flow: mean(f.iter().filter_map(|c| c.mean_flow)),
        peak_flow: mean(f.iter().filter_map(|c| c.peak_flow)),
    }
}

/// Rating by how old the beans were.
#[derive(Debug, Clone, PartialEq)]
pub struct AgeBucket {
    pub from: i64,
    /// Inclusive; `None` for the last, open bucket.
    pub to: Option<i64>,
    pub summary: Summary,
    pub flow: FlowSummary,
}

/// One bag's shots in the range.
#[derive(Debug, Clone)]
pub struct BeanLine {
    pub bean: Option<Bean>,
    pub name: String,
    pub summary: Summary,
    pub last_at: i64,
}

/// Every bag at once: the stats page.
#[derive(Debug, Clone)]
pub struct Overview {
    /// First day counted, or the first shot's day for "all".
    pub from_day: i64,
    pub to_day: i64,
    pub summary: Summary,
    /// Over the shots with a weight curve.
    pub flow: FlowSummary,
    /// Grams of coffee in, over the shots with a dose.
    pub coffee_g: f64,
    pub days_with_shots: usize,
    pub monthly: bool,
    pub periods: Vec<Period>,
    /// Shots by local hour of day.
    pub hours: [usize; 24],
    pub ages: Vec<AgeBucket>,
    /// Most shots first.
    pub beans: Vec<BeanLine>,
}

pub fn week_start(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

pub fn month_start(day: i64) -> i64 {
    let (y, m, _) = pull_domain::rules::civil_from_days(day);
    pull_domain::rules::days_from_civil(y, m, 1)
}

fn next_month(day: i64) -> i64 {
    let (y, m, _) = pull_domain::rules::civil_from_days(day);
    if m == 12 { pull_domain::rules::days_from_civil(y + 1, 1, 1) } else { pull_domain::rules::days_from_civil(y, m + 1, 1) }
}

const AGES: [(i64, Option<i64>); 6] = [(0, Some(6)), (7, Some(13)), (14, Some(20)), (21, Some(27)), (28, Some(41)), (42, None)];

impl Pull {
    /// Stats over the last `days` days (today included), or over everything.
    pub async fn overview(&self, days: Option<i64>, tz: &pull_domain::tz::Tz) -> Result<Overview> {
        let today = tz.day(crate::now());
        let all = self.shots(&ShotQuery { bean_id: None, before: None, limit: 100_000 }).await?;
        let from = days.map(|d| today - d.max(1) + 1);
        let shots: Vec<Brew> = all.into_iter().filter(|s| from.is_none_or(|f| tz.day(s.when()) >= f)).collect();
        let from_day = from.unwrap_or_else(|| shots.last().map(|s| tz.day(s.when())).unwrap_or(today));
        let beans: std::collections::HashMap<String, Bean> = self.beans(None).await?.into_iter().map(|b| (b.row.id.clone(), b)).collect();
        let facts: std::collections::HashMap<String, pull_store::CurveFacts> = self.store().curve_facts().await?.into_iter().map(|f| (f.shot_id.clone(), f)).collect();

        let monthly = today - from_day > 26 * 7;
        let start = |d: i64| if monthly { month_start(d) } else { week_start(d) };
        let mut periods = Vec::new();
        let mut p = start(from_day);
        while p <= today {
            periods.push(Period { start_day: p, shots: 0 });
            p = if monthly { next_month(p) } else { p + 7 };
        }
        let mut hours = [0usize; 24];
        let mut active = std::collections::BTreeSet::new();
        let mut by_age: Vec<Vec<Brew>> = vec![Vec::new(); AGES.len()];
        let mut by_bean: std::collections::HashMap<Option<String>, Vec<Brew>> = Default::default();
        for s in &shots {
            let day = tz.day(s.when());
            active.insert(day);
            let k = start(day);
            if let Some(per) = periods.iter_mut().find(|x| x.start_day == k) {
                per.shots += 1;
            }
            hours[tz.hm(s.when()).0.clamp(0, 23) as usize] += 1;
            let age = s.bean_id.as_ref().and_then(|id| beans.get(id)).and_then(|b| b.row.roast_date.as_deref()).and_then(|rd| pull_domain::rules::days_off_roast(rd, day));
            if let Some(a) = age.filter(|a| *a >= 0)
                && let Some(i) = AGES.iter().position(|(lo, hi)| a >= *lo && hi.is_none_or(|h| a <= h)) {
                    by_age[i].push(s.clone());
                }
            by_bean.entry(s.bean_id.clone()).or_default().push(s.clone());
        }
        let mut lines: Vec<BeanLine> = by_bean
            .into_iter()
            .map(|(id, v)| {
                let bean = id.as_ref().and_then(|i| beans.get(i)).cloned();
                let name = bean.as_ref().map(|b| b.row.name.clone()).or_else(|| v[0].bean_name.clone()).unwrap_or_else(|| "No bean".into());
                BeanLine { bean, name, last_at: v.iter().map(|s| s.when()).max().unwrap_or(0), summary: summarize(&v) }
            })
            .collect();
        lines.sort_by(|a, b| b.summary.shots.cmp(&a.summary.shots).then(b.last_at.cmp(&a.last_at)));
        Ok(Overview {
            from_day,
            to_day: today,
            summary: summarize(&shots),
            flow: flow_summary(&shots, &facts),
            coffee_g: shots.iter().filter_map(|s| s.dose_dg).sum::<i64>() as f64 / 10.0,
            days_with_shots: active.len(),
            monthly,
            periods,
            hours,
            ages: AGES.iter().zip(by_age).filter(|(_, v)| !v.is_empty()).map(|((lo, hi), v)| AgeBucket { from: *lo, to: *hi, summary: summarize(&v), flow: flow_summary(&v, &facts) }).collect(),
            beans: lines,
        })
    }
}

/// Means over filter brews (ratings over the rated ones; the ratio is
/// water to coffee).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrewSummary {
    pub brews: usize,
    pub rated: usize,
    pub rating: Option<f64>,
    pub ratio: Option<f64>,
    pub time_ds: Option<i64>,
    pub coffee_g: f64,
    pub water_g: f64,
}

pub fn summarize_brews(v: &[Brew]) -> BrewSummary {
    let rated: Vec<f64> = v.iter().filter_map(|b| b.rating).map(|r| r as f64).collect();
    let ratios: Vec<f64> = v.iter().filter_map(|b| pull_domain::brew::water_ratio(b.water_dg, b.dose_dg)).collect();
    BrewSummary {
        brews: v.len(),
        rated: rated.len(),
        rating: mean(rated.into_iter()),
        ratio: mean(ratios.into_iter()),
        time_ds: (!v.is_empty()).then(|| v.iter().map(|b| b.duration_ds).sum::<i64>() / v.len() as i64),
        coffee_g: v.iter().filter_map(|b| b.dose_dg).sum::<i64>() as f64 / 10.0,
        water_g: v.iter().filter_map(|b| b.water_dg).sum::<i64>() as f64 / 10.0,
    }
}

/// One brewer (or method, or recipe) in the filter stats.
#[derive(Debug, Clone, PartialEq)]
pub struct GearLine {
    pub id: Option<String>,
    pub name: String,
    pub summary: BrewSummary,
}

/// Filter brews over a range: the summary, and by brewer, method and
/// recipe (most brews first). Espresso has [`Overview`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrewOverview {
    pub summary: BrewSummary,
    pub brewers: Vec<GearLine>,
    pub methods: Vec<GearLine>,
    pub recipes: Vec<GearLine>,
    /// By bag (`id` the bean's; brews without one left out).
    pub beans: Vec<GearLine>,
    /// Brews per week, or per month over long ranges (`shots` counts brews).
    pub monthly: bool,
    pub periods: Vec<Period>,
    /// Brews by local hour of day.
    pub hours: [usize; 24],
}

fn lines(v: &[Brew], key: impl Fn(&Brew) -> Option<(String, String)>) -> Vec<GearLine> {
    let mut by: std::collections::HashMap<Option<String>, (String, Vec<Brew>)> = Default::default();
    for b in v {
        let k = key(b);
        let e = by.entry(k.as_ref().map(|(id, _)| id.clone())).or_insert_with(|| (k.map(|(_, n)| n).unwrap_or_default(), Vec::new()));
        e.1.push(b.clone());
    }
    let mut out: Vec<GearLine> = by.into_iter().filter(|(id, _)| id.is_some()).map(|(id, (name, v))| GearLine { id, name, summary: summarize_brews(&v) }).collect();
    out.sort_by(|a, b| b.summary.brews.cmp(&a.summary.brews).then(a.name.cmp(&b.name)));
    out
}

impl Pull {
    /// Filter brews over the last `days` days (today included), or all.
    pub async fn brew_overview(&self, days: Option<i64>, tz: &pull_domain::tz::Tz) -> Result<BrewOverview> {
        let today = tz.day(crate::now());
        let from = days.map(|d| today - d.max(1) + 1);
        let all = self.brews(&pull_store::BrewQuery { mode: pull_store::BrewMode::Filter, limit: 100_000, ..Default::default() }).await?;
        let v: Vec<Brew> = all.into_iter().filter(|s| from.is_none_or(|f| tz.day(s.when()) >= f)).collect();
        // Weeks or months and hours, as the espresso overview counts them.
        let from_day = from.unwrap_or_else(|| v.last().map(|s| tz.day(s.when())).unwrap_or(today));
        let monthly = today - from_day > 26 * 7;
        let start = |d: i64| if monthly { month_start(d) } else { week_start(d) };
        let mut periods = Vec::new();
        let mut p = start(from_day);
        while p <= today {
            periods.push(Period { start_day: p, shots: 0 });
            p = if monthly { next_month(p) } else { p + 7 };
        }
        let mut hours = [0usize; 24];
        for b in &v {
            let k = start(tz.day(b.when()));
            if let Some(per) = periods.iter_mut().find(|x| x.start_day == k) {
                per.shots += 1;
            }
            hours[tz.hm(b.when()).0.clamp(0, 23) as usize] += 1;
        }
        Ok(BrewOverview {
            summary: summarize_brews(&v),
            brewers: lines(&v, |b| b.brewer_id.clone().map(|id| (id, b.brewer_name.clone().unwrap_or_default()))),
            methods: lines(&v, |b| pull_domain::brew::Method::parse(&b.method).map(|m| (m.as_str().to_owned(), m.label().to_owned()))),
            recipes: lines(&v, |b| b.recipe_id.clone().map(|id| (id, b.recipe_name.clone().unwrap_or_default()))),
            beans: lines(&v, |b| b.bean_id.clone().map(|id| (id, b.bean_name.clone().unwrap_or_default()))),
            monthly,
            periods,
            hours,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_start_on_monday() {
        // 2026-11-26 is a Thursday; its week starts Monday 2026-11-23.
        let thu = pull_domain::rules::days_from_civil(2026, 11, 26);
        assert_eq!(week_start(thu), pull_domain::rules::days_from_civil(2026, 11, 23));
        assert_eq!(week_start(thu - 3), thu - 3);
        assert_eq!(month_start(thu), pull_domain::rules::days_from_civil(2026, 11, 1));
        assert_eq!(next_month(pull_domain::rules::days_from_civil(2026, 12, 1)), pull_domain::rules::days_from_civil(2027, 1, 1));
    }
}
