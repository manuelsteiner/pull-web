//! Filter brews next to espresso shots: the methods, recipe cues read from
//! free text, and what a filter brew's weight curve says (pours, bloom,
//! drawdown).
//!
//! With the brewer, the coffee and the cup all on the scale and tared, the
//! scale shows the water poured: liquid dripping into the cup doesn't move
//! it. So a filter brew's "flow" is the pour rate from the kettle, its
//! rises are pours and its flat stretches are waits.

/// At most 10 minutes at 10 Hz.
pub const MAX_SAMPLES: usize = 6000;

/// How the coffee was made. Espresso is Pull mode; every other method is
/// Brew mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    Espresso,
    Pourover,
    Aeropress,
    Immersion,
    Hybrid,
    Moka,
    Siphon,
    Turkish,
    Coldbrew,
    Other,
}

impl Method {
    /// Every method, espresso first.
    pub const ALL: [Method; 10] =
        [Method::Espresso, Method::Pourover, Method::Aeropress, Method::Immersion, Method::Hybrid, Method::Moka, Method::Siphon, Method::Turkish, Method::Coldbrew, Method::Other];

    /// The filter methods (Brew mode), in the order they are offered.
    pub const FILTER: [Method; 9] = [Method::Pourover, Method::Aeropress, Method::Immersion, Method::Hybrid, Method::Moka, Method::Siphon, Method::Turkish, Method::Coldbrew, Method::Other];

    pub fn as_str(self) -> &'static str {
        match self {
            Method::Espresso => "espresso",
            Method::Pourover => "pourover",
            Method::Aeropress => "aeropress",
            Method::Immersion => "immersion",
            Method::Hybrid => "hybrid",
            Method::Moka => "moka",
            Method::Siphon => "siphon",
            Method::Turkish => "turkish",
            Method::Coldbrew => "coldbrew",
            Method::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Method> {
        Method::ALL.into_iter().find(|m| m.as_str() == s)
    }

    /// A filter method (Brew mode).
    pub fn parse_filter(s: &str) -> Option<Method> {
        Method::parse(s).filter(|m| m.is_filter())
    }

    pub fn is_filter(self) -> bool {
        self != Method::Espresso
    }

    /// "Pour over", "AeroPress".
    pub fn label(self) -> &'static str {
        match self {
            Method::Espresso => "Espresso",
            Method::Pourover => "Pour over",
            Method::Aeropress => "AeroPress",
            Method::Immersion => "Immersion",
            Method::Hybrid => "Steep and drain",
            Method::Moka => "Moka pot",
            Method::Siphon => "Siphon",
            Method::Turkish => "Turkish",
            Method::Coldbrew => "Cold brew",
            Method::Other => "Other",
        }
    }

    /// Brewers it usually means, for hints ("V60, Kalita, Origami…").
    pub fn examples(self) -> &'static str {
        match self {
            Method::Espresso => "",
            Method::Pourover => "V60, Kalita, Chemex, Origami, Stagg X",
            Method::Aeropress => "AeroPress, AeroPress Go",
            Method::Immersion => "French press",
            Method::Hybrid => "Clever, Hario Switch",
            Method::Moka => "Bialetti",
            Method::Siphon => "Hario, Yama",
            Method::Turkish => "Cezve, ibrik",
            Method::Coldbrew => "Jar, Toddy, cold drip",
            Method::Other => "",
        }
    }
}

/// A brew's ratio, water ÷ dose (the filter convention), when both are known.
pub fn water_ratio(water_dg: Option<i64>, dose_dg: Option<i64>) -> Option<f64> {
    match (water_dg, dose_dg) {
        (Some(w), Some(d)) if d > 0 && w > 0 => Some(w as f64 / d as f64),
        _ => None,
    }
}

/// "3:22" for 2020 deciseconds; seconds under ten minutes, minutes and
/// seconds from a minute on; "48 s" under a minute.
pub fn clock(ds: i64) -> String {
    let s = (ds.max(0) + 5) / 10;
    if s < 60 { format!("{s} s") } else { format!("{}:{:02}", s / 60, s % 60) }
}

// --- Recipe cues ---------------------------------------------------------

/// One cue from a recipe's text: a line that starts with a time.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// When it is due, seconds from the start.
    pub at_s: i64,
    /// "to 150 g" in the line: the weight to reach, in grams as written.
    pub to_g: Option<f64>,
    /// The line without its time ("to 150 g, swirl").
    pub text: String,
}

/// The cues in a recipe's text, in time order. A cue is a line that starts
/// with a time, `m:ss` or `0:45` (optionally after a dash or bullet);
/// "to 150 g" in it is the weight to reach. Every other line is a note.
///
/// ```text
/// Rinse paper, preheat.          ← note
/// 0:00 bloom to 50 g, swirl      ← cue at 0 s, to 50 g
/// 0:45 to 150 g                  ← cue at 45 s, to 150 g
/// 1:45 swirl, let it draw down   ← cue at 105 s
/// ```
pub fn cues(text: &str) -> Vec<Cue> {
    let mut out: Vec<Cue> = text.lines().filter_map(cue).collect();
    out.sort_by_key(|c| c.at_s);
    out
}

fn cue(line: &str) -> Option<Cue> {
    let l = line.trim().trim_start_matches(['-', '*', '•', '·']).trim_start();
    let (time, rest) = l.split_once(|c: char| c.is_whitespace()).unwrap_or((l, ""));
    let time = time.trim_end_matches([',', '.', ':', '-', '–']);
    let (m, s) = time.split_once(':')?;
    if m.is_empty() || m.len() > 2 || s.len() != 2 || !m.bytes().all(|b| b.is_ascii_digit()) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (m, s): (i64, i64) = (m.parse().ok()?, s.parse().ok()?);
    if s >= 60 {
        return None;
    }
    let text = rest.trim().trim_start_matches(['-', '–', ':']).trim().to_owned();
    Some(Cue { at_s: m * 60 + s, to_g: to_grams(&text), text })
}

/// "to 150 g", "to 150g", "to 62.5 g" → 150.0.
fn to_grams(text: &str) -> Option<f64> {
    let lower = text.to_lowercase();
    let mut rest = lower.as_str();
    while let Some(i) = rest.find("to ") {
        let after = rest[i + 3..].trim_start();
        let num: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
        let unit = after[num.len()..].trim_start();
        let grams = unit.starts_with("gram") || (unit.starts_with('g') && !unit[1..].starts_with(|c: char| c.is_alphabetic()));
        if !num.is_empty()
            && grams
            && let Ok(v) = num.replace(',', ".").parse::<f64>()
        {
            return Some(v);
        }
        rest = &rest[i + 3..];
    }
    None
}

/// A cue's weight for another amount of water: the recipe was written for
/// `recipe_water_g`, the brew uses `water_g`. Rounded to whole grams.
pub fn scaled(to_g: f64, recipe_water_g: Option<f64>, water_g: Option<f64>) -> f64 {
    match (recipe_water_g, water_g) {
        (Some(r), Some(w)) if r > 0.0 && w > 0.0 => (to_g * w / r).round(),
        _ => to_g,
    }
}

// --- Taps during a brew -------------------------------------------------

/// What a tap during a brew marks.
pub const MARKS: [&str; 4] = ["bloom", "first_drip", "press", "drawdown"];

/// `[[t_ds, "bloom"], …]` from a body: known kinds, times 0–60 min, at
/// most 50, sorted by time.
pub fn marks(v: &serde_json::Value) -> Result<Vec<(i64, String)>, String> {
    let arr = v.as_array().ok_or("marks is not an array")?;
    if arr.len() > 50 {
        return Err("at most 50 marks".into());
    }
    let mut out = Vec::with_capacity(arr.len());
    for (i, m) in arr.iter().enumerate() {
        let pair = m.as_array().filter(|a| a.len() == 2).ok_or_else(|| format!("mark {i} is not [t, kind]"))?;
        let t = pair[0].as_i64().filter(|t| (0..=36000).contains(t)).ok_or_else(|| format!("mark {i}: t is 0 to 36000"))?;
        let k = pair[1].as_str().filter(|k| MARKS.contains(k)).ok_or_else(|| format!("mark {i}: kind is one of {}", MARKS.join(", ")))?;
        out.push((t, k.to_owned()));
    }
    out.sort_by_key(|m| m.0);
    Ok(out)
}

/// "First drip".
pub fn mark_label(kind: &str) -> &'static str {
    match kind {
        "bloom" => "Bloom",
        "first_drip" => "First drip",
        "press" => "Press",
        "drawdown" => "Drawdown",
        _ => "Mark",
    }
}

// --- What a filter brew's curve says ---------------------------------------

/// One pour: weight rising at more than [`POURING_G_S`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pour {
    pub start_ds: i64,
    pub end_ds: i64,
    /// Weight at its start and end, 0.1 g.
    pub from_dg: i64,
    pub to_dg: i64,
}

/// Facts from a filter brew's curve.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub pours: Vec<Pour>,
    /// The first pour and the wait after it, when there was a second pour:
    /// `(seconds until the second pour, weight of the first pour)`.
    pub bloom: Option<(i64, i64)>,
    /// From the end of the last pour to the stop, 0.1 s.
    pub drawdown_ds: Option<i64>,
    /// Mean pour rate while pouring (waits left out), g/s.
    pub pour_rate: Option<f64>,
    /// The highest smoothed pour rate, g/s.
    pub peak_rate: Option<f64>,
}

/// Pouring: the smoothed rate above 1 g/s.
pub const POURING_G_S: f64 = 1.0;

/// A pour raises the settled weight by at least this, 0.1 g.
pub const RAISES_DG: i64 = 30;
/// Settled: the weight within this, 0.1 g ...
pub const STILL_DG: i64 = 5;
/// ... for at least this long, 0.1 s.
pub const STILL_DS: i64 = 15;

/// Where the scale held still: `(start_ds, end_ds, weight_dg)`, in time
/// order. The weight is the stretch's last reading.
pub fn settled(samples: &[(i64, i64)]) -> Vec<(i64, i64, i64)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < samples.len() {
        let (mut lo, mut hi) = (samples[i].1, samples[i].1);
        let mut j = i;
        while j + 1 < samples.len() {
            let w = samples[j + 1].1;
            if w.max(hi) - w.min(lo) > STILL_DG {
                break;
            }
            lo = lo.min(w);
            hi = hi.max(w);
            j += 1;
        }
        if samples[j].0 - samples[i].0 >= STILL_DS {
            out.push((samples[i].0, samples[j].0, samples[j].1));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// The water poured by the stop: the last settled weight near the most (water
/// poured never goes down; a brewer lifted off settles lower), or the weight
/// at the stop when that is higher by a pour's worth (still pouring). A
/// swirl never settles. Nothing settled: the weight at the stop, or the most
/// read when the stop's is lower by over 5 g.
pub fn water_dg(samples: &[(i64, i64)]) -> Option<i64> {
    let last = samples.last()?.1;
    let most = samples.iter().map(|p| p.1).max()?;
    // The last settled weight near the most (drift of a few tenths is no lift).
    let still = settled(samples);
    let top = still.iter().map(|s| s.2).max();
    let water = match top.and_then(|m| still.iter().rev().find(|s| s.2 >= m - STILL_DG)).map(|s| s.2) {
        Some(w) if last < w + RAISES_DG => w,
        Some(_) => last,
        None if last < most - 50 => most,
        None => last,
    };
    (water > 0).then_some(water)
}

/// Pours, bloom, drawdown and pour rate from `[(t_ds, w_dg)]`; `stop_ds`
/// is the brew's duration (0: the last sample).
pub fn facts(samples: &[(i64, i64)], stop_ds: i64) -> Facts {
    let flow = crate::curve::flow_series(samples, 0);
    if flow.len() < 2 {
        return Facts::default();
    }
    let weight_at = |t: i64| samples.iter().take_while(|(u, _)| *u <= t).last().or(samples.first()).map(|p| p.1).unwrap_or(0);
    let mut pours: Vec<Pour> = Vec::new();
    let mut open: Option<i64> = None;
    for (t, f) in &flow {
        match (open, *f > POURING_G_S) {
            (None, true) => open = Some(*t),
            (Some(s), false) => {
                pours.push(Pour { start_ds: s, end_ds: *t, from_dg: weight_at(s), to_dg: weight_at(*t) });
                open = None;
            }
            _ => {}
        }
    }
    if let Some(s) = open {
        let t = flow.last().map(|p| p.0).unwrap_or(s);
        pours.push(Pour { start_ds: s, end_ds: t, from_dg: weight_at(s), to_dg: weight_at(t) });
    }
    // A blip (a bump of the table, a spoon) is not a pour: under a second
    // and under 3 g. Nor is what leaves the scale where it was, however much
    // it moves on the way (a swirl, a stir): a pour raises the settled
    // weight. Pours split by a short dip in rate are one pour.
    let still = settled(samples);
    let last_w = samples.last().map(|p| p.1).unwrap_or(0);
    // Settled before: the most of the stretches begun by the pour's start
    // (water poured never goes down: a brewer lifted off to swirl settles
    // lower). After: the first begun since, reaching past its end (the
    // stop's weight if none).
    let before = |p: &Pour| still.iter().filter(|s| s.0 <= p.start_ds).map(|s| s.2).max().unwrap_or(0);
    let after = |p: &Pour| still.iter().find(|s| s.0 > p.start_ds && s.1 >= p.end_ds).map(|s| s.2).unwrap_or(last_w);
    pours.retain(|p| p.end_ds - p.start_ds >= 10 || p.to_dg - p.from_dg >= 30);
    pours.retain(|p| after(p) - before(p) >= RAISES_DG);
    let mut merged: Vec<Pour> = Vec::new();
    for p in pours {
        match merged.last_mut() {
            Some(last) if p.start_ds - last.end_ds < 15 => {
                last.end_ds = p.end_ds;
                last.to_dg = p.to_dg;
            }
            _ => merged.push(p),
        }
    }
    let pours = merged;
    let stop = if stop_ds > 0 { stop_ds } else { samples.last().map(|p| p.0).unwrap_or(0) };
    let bloom = match (pours.first(), pours.get(1)) {
        (Some(a), Some(b)) => Some((b.start_ds / 10, a.to_dg - a.from_dg)),
        _ => None,
    };
    let drawdown_ds = pours.last().map(|p| stop - p.end_ds).filter(|d| *d > 0);
    let poured_ds: i64 = pours.iter().map(|p| p.end_ds - p.start_ds).sum();
    let poured_dg: i64 = pours.iter().map(|p| p.to_dg - p.from_dg).sum();
    let pour_rate = (poured_ds >= 10).then(|| ((poured_dg as f64 / poured_ds as f64) * 100.0).round() / 100.0);
    // The fastest pouring, inside the pours (a swirl's spike is no pour).
    let peak_rate = flow
        .iter()
        .filter(|(t, _)| pours.iter().any(|p| (p.start_ds..=p.end_ds).contains(t)))
        .map(|(_, f)| *f)
        .fold(None, |m: Option<f64>, f| Some(m.map_or(f, |m| m.max(f))));
    Facts { pours, bloom, drawdown_ds, pour_rate, peak_rate }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn methods_round_trip() {
        for m in Method::ALL {
            assert_eq!(Method::parse(m.as_str()), Some(m));
        }
        assert_eq!(Method::parse_filter("espresso"), None);
        assert_eq!(Method::parse_filter("aeropress"), Some(Method::Aeropress));
        assert_eq!(Method::parse("v60"), None);
        assert_eq!(Method::FILTER.len() + 1, Method::ALL.len());
    }

    #[test]
    fn clock_reads_like_a_timer() {
        assert_eq!(clock(286), "29 s");
        assert_eq!(clock(2020), "3:22");
        assert_eq!(clock(600), "1:00");
        assert_eq!(clock(36000), "60:00");
    }

    #[test]
    fn cues_come_from_lines_with_a_time() {
        let text = "Rinse paper, preheat.\n0:00 bloom to 50 g, swirl\n0:45 to 150 g\n- 1:15 to 250g\n1:45 swirl, let it draw down\nAim for about 3:00.";
        let c = cues(text);
        assert_eq!(c.len(), 4);
        assert_eq!(c[0], Cue { at_s: 0, to_g: Some(50.0), text: "bloom to 50 g, swirl".into() });
        assert_eq!(c[1].at_s, 45);
        assert_eq!(c[1].to_g, Some(150.0));
        assert_eq!(c[2].at_s, 75);
        assert_eq!(c[2].to_g, Some(250.0));
        assert_eq!(c[3], Cue { at_s: 105, to_g: None, text: "swirl, let it draw down".into() });
    }

    #[test]
    fn not_every_number_is_a_cue() {
        assert!(cues("Grind 24 clicks\n18:4 nonsense\n1:75 to 3 g\n94 °C water\nratio 1:16").is_empty());
        assert_eq!(cues("10:30 stir")[0].at_s, 630);
        assert_eq!(cues("2:00, press gently")[0].text, "press gently");
        assert_eq!(cues("1:00 add water to 200 grams")[0].to_g, Some(200.0));
        assert_eq!(cues("1:00 to the brim")[0].to_g, None);
    }

    #[test]
    fn cues_are_in_time_order() {
        let c = cues("1:00 b\n0:30 a");
        assert_eq!(c.iter().map(|c| c.at_s).collect::<Vec<_>>(), vec![30, 60]);
    }

    #[test]
    fn weights_scale_with_the_water() {
        assert_eq!(scaled(150.0, Some(250.0), Some(200.0)), 120.0);
        assert_eq!(scaled(150.0, None, Some(200.0)), 150.0);
        assert_eq!(scaled(150.0, Some(250.0), None), 150.0);
    }

    #[test]
    fn ratio_is_water_over_dose() {
        assert_eq!(water_ratio(Some(2500), Some(150)).map(|r| (r * 10.0).round() / 10.0), Some(16.7));
        assert_eq!(water_ratio(None, Some(150)), None);
        assert_eq!(water_ratio(Some(2500), Some(0)), None);
    }

    /// A V60: 45 g bloom over 8 s, wait to 0:42, pour to 150 g by 1:02,
    /// wait, pour to 250 g by 1:55, draw down to 3:22.
    fn v60() -> Vec<(i64, i64)> {
        let mut w = 0.0f64;
        (0..=2020)
            .step_by(1)
            .map(|t| {
                let r = if (20..100).contains(&t) {
                    5.6
                } else if (420..620).contains(&t) {
                    5.25
                } else if (820..1150).contains(&t) {
                    3.03
                } else {
                    0.0
                };
                w += r; // 0.1 g per 0.1 s at r g/s
                (t, w.min(2500.0).round() as i64)
            })
            .collect()
    }

    #[test]
    fn a_v60_has_three_pours_a_bloom_and_a_drawdown() {
        let f = facts(&v60(), 2020);
        assert_eq!(f.pours.len(), 3, "{:?}", f.pours);
        let (until, bloom_dg) = f.bloom.unwrap();
        assert!((40..=44).contains(&until), "bloom until {until}");
        assert!((430..=470).contains(&bloom_dg), "bloom {bloom_dg}");
        let d = f.drawdown_ds.unwrap();
        assert!((850..=890).contains(&d), "drawdown {d}");
        let r = f.pour_rate.unwrap();
        assert!((3.5..=5.5).contains(&r), "rate {r}");
    }

    #[test]
    fn a_flat_curve_has_no_pours() {
        let flat: Vec<(i64, i64)> = (0..300).map(|t| (t, 0)).collect();
        let f = facts(&flat, 300);
        assert!(f.pours.is_empty());
        assert_eq!(f.bloom, None);
        assert_eq!(f.drawdown_ds, None);
    }

    /// The 18 Dec Origami brew's last pour and the swirl after it: 252.1 g
    /// held, up to 257, down to 200, back to 252.1, then the drawdown.
    fn swirled() -> Vec<(i64, i64)> {
        // A 5 g/s pour from 2 s to 252.1 g, held to 70 s.
        let mut s: Vec<(i64, i64)> = (0..=700).map(|t| (t, ((t - 20).max(0) * 5).min(2521))).collect();
        let swirl = [2571, 2555, 2336, 2085, 2005, 2108, 2033, 2214, 2432];
        let mut t = 700;
        for w in swirl {
            for _ in 0..5 {
                t += 1;
                s.push((t, w));
            }
        }
        s.extend((t + 1..=t + 750).map(|t| (t, 2519)));
        s
    }

    #[test]
    fn a_swirl_is_not_a_pour() {
        let s = swirled();
        let stop = s.last().unwrap().0;
        let f = facts(&s, stop);
        assert_eq!(f.pours.len(), 1, "{:?}", f.pours);
        let p = f.pours[0];
        assert!(p.end_ds < 600, "the pour ends before the swirl: {p:?}");
        assert_eq!(f.drawdown_ds, Some(stop - p.end_ds));
        assert!(f.peak_rate.unwrap() < 10.0, "peak {:?}", f.peak_rate);
    }

    #[test]
    fn lifting_the_brewer_to_swirl_is_not_a_pour() {
        // Lifted for 3 s (the tared scale reads minus the brewer), set back.
        let mut s: Vec<(i64, i64)> = swirled().into_iter().take(701).collect();
        s.extend((701..=730).map(|t| (t, -3900)));
        s.extend((731..=1500).map(|t| (t, 2520)));
        let f = facts(&s, 1500);
        assert_eq!(f.pours.len(), 1, "{:?}", f.pours);
        assert_eq!(water_dg(&s), Some(2520));
    }

    #[test]
    fn water_is_the_last_settled_weight_near_the_most() {
        let s = swirled();
        assert_eq!(water_dg(&s), Some(2519));
        // Stopped mid-swirl: the weight before it.
        assert_eq!(water_dg(&s[..s.len() - 760]), Some(2521));
        // Lifted off at the end.
        let mut lifted = s.clone();
        let t = lifted.last().unwrap().0;
        lifted.extend((t + 1..t + 5).map(|t| (t, 0)));
        assert_eq!(water_dg(&lifted), Some(2519));
        // Lifted off, and what's left settled before the stop.
        let mut off = s.clone();
        let t = off.last().unwrap().0;
        off.extend((t + 1..t + 40).map(|t| (t, 609)));
        assert_eq!(water_dg(&off), Some(2519));
        // Still pouring at the stop: the weight at the stop.
        let v = v60();
        assert_eq!(water_dg(&v[..1000]), Some(v[999].1));
        assert_eq!(water_dg(&[(0, 0), (1, 3)]), Some(3));
    }

    #[test]
    fn a_bump_is_not_a_pour() {
        let mut s: Vec<(i64, i64)> = (0..400).map(|t| (t, 0)).collect();
        for p in s.iter_mut().filter(|p| (100..104).contains(&p.0)) {
            p.1 = 20;
        }
        assert!(facts(&s, 400).pours.is_empty());
    }
}
