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
}

#[derive(Debug, Clone)]
pub struct BeanStats {
    /// All of the bag's shots, newest first.
    pub shots: Vec<Brew>,
    pub summary: Summary,
    pub days: Vec<Day>,
    /// The previous bag of the same coffee (same name and roaster) and its summary.
    pub previous: Option<(Bean, Summary)>,
}

impl Pull {
    pub async fn bean_stats(&self, bean: &Bean, tz: &pull_domain::tz::Tz) -> Result<BeanStats> {
        let shots = self.shots(&ShotQuery { bean_id: Some(bean.row.id.clone()), before: None, limit: 2000 }).await?;
        let mut days: Vec<Day> = Vec::new();
        if let Some(rd) = bean.row.roast_date.as_deref() {
            let mut by: std::collections::BTreeMap<i64, Vec<Brew>> = Default::default();
            for s in &shots {
                if let Some(d) = pull_domain::rules::days_off_roast(rd, tz.day(s.when())) {
                    by.entry(d).or_default().push(s.clone());
                }
            }
            days = by.into_iter().map(|(d, v)| Day { days_off_roast: d, summary: summarize(&v) }).collect();
        }
        let previous = match self.store().previous_bag(&bean.row.id).await? {
            Some(prev) => {
                let ps = self.shots(&ShotQuery { bean_id: Some(prev.row.id.clone()), before: None, limit: 2000 }).await?;
                (!ps.is_empty()).then(|| (prev, summarize(&ps)))
            }
            None => None,
        };
        Ok(BeanStats { summary: summarize(&shots), shots, days, previous })
    }
}
