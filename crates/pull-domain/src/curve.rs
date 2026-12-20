//! A shot's weight curve: `[[t_ds, w_dg], …]` from the ShotStopper (shot
//! clock in 0.1 s, weight in 0.1 g, signed; pre-tare samples already
//! dropped by the hub), about 10 per second, and the numbers derived from it.
//!
//! A bad curve never costs the shot: [`parse`] says why it was ignored and
//! the shot is saved without it.

use serde_json::Value;

/// At most 300 s at 10 Hz.
pub const MAX_SAMPLES: usize = 3000;
/// Bump when [`derive`] changes; stored curves are then derived again.
/// 2 (27 Nov): only the samples up to the stop count (the drip after it
/// diluted the mean and made the end flow the drip's).
/// 3 (28 Nov): with pre-brewing, first drops count from the end of the
/// pause, as the first 1 g rise over the weight then; what came through
/// during pre-brewing is kept on its own.
pub const ALGO: i64 = 3;

const W_MIN: i64 = -1000; // −100.0 g
const W_MAX: i64 = 20000; // 2000.0 g
/// A filter brew's scale reads below zero while the brewer is lifted off
/// (to swirl): minus the brewer and its water.
const W_MIN_BREW: i64 = -20000; // −2000.0 g
const T_MAX: i64 = 6000; // 600.0 s

#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    pub samples: Vec<(i64, i64)>,
    /// How many samples the ShotStopper produced (≥ `samples.len()`); the
    /// difference was lost over BLE.
    pub total: i64,
    /// What parsing repaired (dropped, sorted, thinned), for the log.
    pub notes: Vec<String>,
}

/// `samples` and `samples_total` from a body. `Ok(None)`: no `samples` key.
/// Odd samples are dropped, not the curve (see [`Curve::notes`]).
/// `Err(reason)`: no curve in it (not an array, under 2 usable samples).
pub fn parse(samples: Option<&Value>, total: Option<&Value>, duration_ds: i64) -> Result<Option<Curve>, String> {
    parse_up_to(samples, total, duration_ds, MAX_SAMPLES, T_MAX, W_MIN)
}

/// A filter brew's curve: up to [`crate::brew::MAX_SAMPLES`] samples (10
/// minutes at 10 Hz) over at most an hour.
pub fn parse_brew(samples: Option<&Value>, total: Option<&Value>, duration_ds: i64) -> Result<Option<Curve>, String> {
    parse_up_to(samples, total, duration_ds, crate::brew::MAX_SAMPLES, 36000, W_MIN_BREW)
}

fn parse_up_to(samples: Option<&Value>, total: Option<&Value>, duration_ds: i64, max_samples: usize, t_cap: i64, w_min: i64) -> Result<Option<Curve>, String> {
    let Some(v) = samples else { return Ok(None) };
    let arr = v.as_array().ok_or("samples is not an array")?;
    // Keep what can be used, drop the rest: one odd sample never costs the
    // curve. The shot clock may run a little past the saved duration (drips).
    let t_max = if duration_ds > 0 { duration_ds + 100 } else { t_cap };
    let num = |v: &Value| v.as_i64().or_else(|| v.as_f64().filter(|f| f.is_finite() && f.abs() < 1e12).map(|f| f.round() as i64));
    let (mut malformed, mut off_clock, mut off_scale) = (0, 0, 0);
    let mut out = Vec::with_capacity(arr.len());
    for p in arr {
        let Some((t, w)) = p.as_array().filter(|a| a.len() == 2).and_then(|a| Some((num(&a[0])?, num(&a[1])?))) else {
            malformed += 1;
            continue;
        };
        if !(0..=t_max).contains(&t) {
            off_clock += 1;
        } else if !(w_min..=W_MAX).contains(&w) {
            off_scale += 1;
        } else {
            out.push((t, w));
        }
    }
    let mut notes = Vec::new();
    for (n, what) in [(malformed, "not [t, w]"), (off_clock, "outside 0..={t_max} ds"), (off_scale, "outside {w_min}..={W_MAX} dg")] {
        if n > 0 {
            notes.push(format!("{n} dropped: {}", what.replace("{t_max}", &t_max.to_string()).replace("{w_min}", &w_min.to_string()).replace("{W_MAX}", &W_MAX.to_string())));
        }
    }
    if out.windows(2).any(|w| w[1].0 < w[0].0) {
        out.sort_by_key(|p| p.0);
        notes.push("sorted by time".into());
    }
    if out.len() < 2 {
        return Err(format!("{} usable samples of {}; a curve needs 2", out.len(), arr.len()));
    }
    let dropped = (arr.len() - out.len()) as i64;
    let n = out.len() as i64;
    // Produced by the scale; less what was dropped here, so "lost" stays what
    // Bluetooth lost.
    let mut total = match total.and_then(|v| v.as_i64()) {
        Some(t) if t >= n + dropped && t <= 100 * max_samples as i64 => t - dropped,
        None if total.is_none_or(|v| v.is_null()) => n,
        _ => {
            notes.push("samples_total replaced by the count".into());
            n
        }
    };
    if out.len() > max_samples {
        // Every k-th, the last kept (as the app thins); the total scales.
        let step = out.len().div_ceil(max_samples - 1);
        let last = *out.last().unwrap();
        let mut thin: Vec<(i64, i64)> = out.iter().step_by(step).copied().collect();
        if thin.last() != Some(&last) {
            if thin.len() >= max_samples {
                thin.pop();
            }
            thin.push(last);
        }
        notes.push(format!("thinned {} to {}", out.len(), thin.len()));
        total = ((total as f64) * thin.len() as f64 / out.len() as f64).round().max(thin.len() as f64) as i64;
        out = thin;
    }
    Ok(Some(Curve { samples: out, total, notes }))
}

/// Numbers from a curve (algorithm [`ALGO`]). Flows in g/s: a slope in
/// 0.1 g per 0.1 s is grams per second. All four are `None` without first
/// drops (as pull-hub's `curves.pb.js`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Derived {
    /// First time the weight reaches 1 g and stays there for a second.
    pub first_drops_ds: Option<i64>,
    /// From first drops to the stop.
    pub mean_flow: Option<f64>,
    /// Highest smoothed flow (2 s window) between first drops and the stop.
    pub peak_flow: Option<f64>,
    /// Flow over the last 2 s before the stop.
    pub end_flow: Option<f64>,
    /// Weight (0.1 g) at the end of pre-brewing, when it reached 1 g.
    pub prebrew_dg: Option<i64>,
}

/// Least-squares slope of the samples with `lo <= t <= hi` (≥ 3 of them,
/// over at least 0.3 s).
fn slope(s: &[(i64, i64)], lo: i64, hi: i64) -> Option<f64> {
    let pts: Vec<(f64, f64)> = s.iter().filter(|(t, _)| *t >= lo && *t <= hi).map(|(t, w)| (*t as f64, *w as f64)).collect();
    if pts.len() < 3 || pts.last()?.0 - pts.first()?.0 < 3.0 {
        return None;
    }
    let n = pts.len() as f64;
    let (mt, mw) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let num: f64 = pts.iter().map(|p| (p.0 - mt) * (p.1 - mw)).sum();
    let den: f64 = pts.iter().map(|p| (p.0 - mt).powi(2)).sum();
    (den > 0.0).then(|| num / den)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Smoothed flow (g/s) at each sample time from `from` on: the slope over
/// ±1 s (scale noise at 10 Hz makes anything shorter jumpy).
pub fn flow_series(s: &[(i64, i64)], from: i64) -> Vec<(i64, f64)> {
    s.iter().filter(|(t, _)| *t >= from).filter_map(|(t, _)| slope(s, t - 10, t + 10).map(|f| (*t, round2(f)))).collect()
}

/// `stop_ds`: the shot's duration on the ShotStopper's clock. The curve
/// runs on for ~3 s of drip after it (the ShotStopper sends until FF14), so
/// only the samples up to the stop count; `0` (unknown) uses all of them.
/// `pre_brew`: `(in, out)` in 0.1 s when the shot had pre-brewing: pump on
/// for `in`, a pause for `out`, both on the shot clock from 0.
pub fn derive(all: &[(i64, i64)], stop_ds: i64, pre_brew: Option<(i64, i64)>) -> Derived {
    let end = if stop_ds > 0 { all.partition_point(|(t, _)| *t <= stop_ds) } else { all.len() };
    let s = &all[..end];
    if s.len() < 2 {
        return Derived::default();
    }
    // After pre-brewing, drops count as a rise over the weight then.
    let (from_t, base) = match pre_brew.map(|(i, o)| i + o).filter(|t| *t > 0) {
        Some(t0) => (t0, s.iter().take_while(|(t, _)| *t <= t0).last().or(s.first()).map(|p| p.1).unwrap_or(0)),
        None => (0, 0),
    };
    let prebrew_dg = pre_brew.and(Some(base)).filter(|w| *w >= 10);
    let risen = |w: i64| w - base >= 10;
    let Some(first) = s.iter().enumerate().find(|(i, (t, w))| *t >= from_t && risen(*w) && s[*i..].iter().take_while(|(u, _)| *u <= t + 10).all(|(_, x)| risen(*x))).map(|(i, _)| i) else {
        return Derived { prebrew_dg, ..Derived::default() };
    };
    let (t_end, w_end) = s[s.len() - 1];
    let (t0, w0) = s[first];
    let mean_flow = (t_end - t0 >= 10).then(|| round2((w_end - w0) as f64 / (t_end - t0) as f64));
    let peak_flow = flow_series(s, t0).into_iter().map(|(_, f)| f).fold(None, |m: Option<f64>, f| Some(m.map_or(f, |m| m.max(f))));
    let end_flow = slope(s, t_end - 20, t_end).map(round2);
    Derived { first_drops_ds: Some(t0), mean_flow, peak_flow, end_flow, prebrew_dg }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_brew_curve_may_read_below_zero_while_the_brewer_is_lifted() {
        let v = serde_json::json!([[0, 0], [10, 500], [20, -1147], [30, 510]]);
        assert_eq!(parse_brew(Some(&v), None, 30).unwrap().unwrap().samples[2], (20, -1147));
        assert_eq!(parse(Some(&v), None, 30).unwrap().unwrap().samples.len(), 3, "a shot keeps its range: the sample is dropped");
        assert_eq!(parse_brew(Some(&serde_json::json!([[0, 0], [1, -20001], [2, 5]])), None, 2).unwrap().unwrap().samples, vec![(0, 0), (2, 5)]);
    }

    /// 3 s of nothing, then 2 g/s until 30 s, sampled at 10 Hz.
    fn shot() -> Vec<(i64, i64)> {
        (0..=300).map(|t| (t, if t < 30 { 0 } else { (t - 30) * 2 })).collect()
    }

    #[test]
    fn derives_first_drops_and_flow() {
        let d = derive(&shot(), 300, None);
        // 1 g at 3.5 s (w = 10 dg).
        assert_eq!(d.first_drops_ds, Some(35));
        assert_eq!(d.mean_flow, Some(2.0));
        assert_eq!(d.peak_flow, Some(2.0));
        assert_eq!(d.end_flow, Some(2.0));
    }

    #[test]
    fn a_blip_is_not_first_drops() {
        let mut s = shot();
        s[5].1 = 15; // a bump on the scale at 0.5 s
        assert_eq!(derive(&s, 300, None).first_drops_ds, Some(35));
    }

    /// 2 g/s until the stop at 25 s, then 3 s of drip at 0.2 g/s.
    #[test]
    fn the_drip_after_the_stop_does_not_count() {
        let mut s: Vec<(i64, i64)> = (0..=250).map(|t| (t, if t < 30 { 0 } else { (t - 30) * 2 })).collect();
        let w_stop = s.last().unwrap().1;
        s.extend((251..=280).map(|t| (t, w_stop + (t - 250) / 5)));
        let d = derive(&s, 250, None);
        assert_eq!((d.mean_flow, d.end_flow, d.peak_flow), (Some(2.0), Some(2.0), Some(2.0)));
        // Without the stop the drip shows: the end flow is the drip's.
        let all = derive(&s, 0, None);
        assert!(all.end_flow.unwrap() < 0.5 && all.mean_flow.unwrap() < 2.0, "{all:?}");
    }

    /// Pump on 1.5 s (1.2 g drips through), pause 3 s, drops from 6.0 s.
    #[test]
    fn first_drops_after_pre_brewing() {
        let s: Vec<(i64, i64)> = (0..=280)
            .map(|t| {
                let w = match t {
                    0..=14 => 0,
                    15..=44 => 12, // 1.2 g came through while the pump ran
                    45..=59 => 14, // nothing new in the first 1.5 s after the pause
                    _ => 14 + (t - 60) * 2,
                };
                (t, w)
            })
            .collect();
        let d = derive(&s, 280, Some((15, 30)));
        assert_eq!(d.prebrew_dg, Some(14));
        // 1 g over the 1.4 g at 4.5 s: 2.4 g, reached at 6.5 s.
        assert_eq!(d.first_drops_ds, Some(65));
        assert_eq!(d.mean_flow, Some(2.0));
        // Without the setting the 1.2 g would have been first drops.
        assert_eq!(derive(&s, 280, None).first_drops_ds, Some(15));
        // Under 1 g during pre-brewing: no note.
        let dry: Vec<(i64, i64)> = s.iter().map(|&(t, w)| (t, if t < 60 { 5 } else { w })).collect();
        assert_eq!(derive(&dry, 280, Some((15, 30))).prebrew_dg, None);
    }

    #[test]
    fn nothing_without_first_drops() {
        let flat: Vec<(i64, i64)> = (0..=100).map(|t| (t, 3)).collect();
        assert_eq!(derive(&flat, 100, None), Derived::default());
    }

    #[test]
    fn parses_and_rejects() {
        let ok = json!([[0, 0], [1, -2], [2, 5]]);
        let c = parse(Some(&ok), Some(&json!(5)), 280).unwrap().unwrap();
        assert_eq!((c.samples.len(), c.total, c.notes.len()), (3, 5, 0));
        assert_eq!(parse(Some(&ok), None, 0).unwrap().unwrap().total, 3);
        assert_eq!(parse(None, None, 280), Ok(None));
        // No curve in it: refused.
        for bad in [json!("x"), json!([[0, 0]]), json!([[0, 0], [1]]), json!([[0, 0], [1, 99999]]), json!([[0, 0], [9999, 0]])] {
            assert!(parse(Some(&bad), None, 280).is_err(), "{bad}");
        }
    }

    #[test]
    fn odd_samples_are_dropped_not_the_curve() {
        // A wild weight, a sample past the stop, one malformed: the rest stays.
        let v = json!([[0, 0], [1, 10], [2, 99999], [3, 30], [3000, 40], [4, "x"], [5, 50]]);
        let c = parse(Some(&v), Some(&json!(9)), 280).unwrap().unwrap();
        assert_eq!(c.samples, vec![(0, 0), (1, 10), (3, 30), (5, 50)]);
        assert_eq!(c.total, 6, "the 3 dropped here aren't lost over Bluetooth");
        assert_eq!(c.notes.len(), 3, "{:?}", c.notes);
        // Out of order: sorted. Fractions: rounded.
        let c = parse(Some(&json!([[5, 0], [4, 1.5]])), None, 280).unwrap().unwrap();
        assert_eq!(c.samples, vec![(4, 2), (5, 0)]);
        // A total under the count: the count.
        assert_eq!(parse(Some(&json!([[0, 0], [1, 1], [2, 2]])), Some(&json!(2)), 280).unwrap().unwrap().total, 3);
        // Too many: thinned, first and last kept.
        let long: Vec<Value> = (0..=MAX_SAMPLES as i64).map(|t| json!([t, t])).collect();
        let c = parse(Some(&Value::Array(long)), None, 0).unwrap().unwrap();
        assert!(c.samples.len() <= MAX_SAMPLES && c.samples[0] == (0, 0) && *c.samples.last().unwrap() == (MAX_SAMPLES as i64, MAX_SAMPLES as i64));
        assert_eq!(c.total, c.samples.len() as i64);
    }
}
