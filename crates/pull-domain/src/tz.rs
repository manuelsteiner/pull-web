//! Local time for a hub: a POSIX TZ rule with summer time, or a fixed offset.
//! Only what the server needs: today's day number and the local time of day
//! for grouping shots. Supports the form the hub supports
//! (`STDoffset[DST[offset],Mm.w.d[/time],Mm.w.d[/time]]`).

use crate::Unix;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tz {
    std_offset: i64,
    dst: Option<(i64, Rule, Rule)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rule {
    month: i64,
    week: i64,
    day: i64,
    time: i64,
}

impl Tz {
    pub fn fixed(offset_s: i64) -> Tz {
        Tz { std_offset: offset_s, dst: None }
    }

    /// Parse a POSIX TZ rule; `None` if it is not in the supported form.
    pub fn parse(rule: &str) -> Option<Tz> {
        let mut p = Parser { s: rule.as_bytes(), i: 0 };
        p.name()?;
        let std = -p.offset()?;
        if p.done() {
            return Some(Tz { std_offset: std, dst: None });
        }
        p.name()?;
        let dst = if p.peek() == Some(b',') { std + 3600 } else { -p.offset()? };
        p.expect(b',')?;
        let a = p.rule()?;
        p.expect(b',')?;
        let b = p.rule()?;
        p.done().then_some(Tz { std_offset: std, dst: Some((dst, a, b)) })
    }

    /// Seconds east of UTC at `t`.
    pub fn offset_at(&self, t: Unix) -> i64 {
        let Some((dst, start, end)) = self.dst else { return self.std_offset };
        let (y, _, _) = crate::rules::civil_from_days((t + self.std_offset).div_euclid(86400));
        let s = start.at(y) - self.std_offset;
        let e = end.at(y) - dst;
        let in_dst = if s < e { t >= s && t < e } else { t >= s || t < e };
        if in_dst { dst } else { self.std_offset }
    }

    /// Local day number (days since the epoch) at `t`.
    /// The instant a local wall-clock time (seconds since 1970-01-01 00:00
    /// local) stands for.
    pub fn local_to_unix(&self, local: i64) -> Unix {
        let first = local - self.offset_at(local);
        local - self.offset_at(first)
    }

    pub fn day(&self, t: Unix) -> i64 {
        (t + self.offset_at(t)).div_euclid(86400)
    }

    /// Local (hour, minute) at `t`.
    pub fn hm(&self, t: Unix) -> (i64, i64) {
        let s = (t + self.offset_at(t)).rem_euclid(86400);
        (s / 3600, s % 3600 / 60)
    }
}

impl Rule {
    /// Local wall time (seconds since the epoch, as if UTC) when it applies in year `y`.
    fn at(self, y: i64) -> i64 {
        let first = crate::rules::days_from_civil(y, self.month, 1);
        let wd_first = (first + 4).rem_euclid(7); // 1970-01-01 was a Thursday (4)
        let mut day = first + (self.day - wd_first).rem_euclid(7) + (self.week - 1) * 7;
        let next_month = if self.month == 12 { crate::rules::days_from_civil(y + 1, 1, 1) } else { crate::rules::days_from_civil(y, self.month + 1, 1) };
        while day >= next_month {
            day -= 7;
        }
        day * 86400 + self.time
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn done(&self) -> bool {
        self.i == self.s.len()
    }
    fn expect(&mut self, c: u8) -> Option<()> {
        (self.peek()? == c).then(|| self.i += 1)
    }
    fn name(&mut self) -> Option<()> {
        if self.peek() == Some(b'<') {
            let end = self.s[self.i..].iter().position(|&c| c == b'>')?;
            self.i += end + 1;
            return Some(());
        }
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        (self.i - start >= 3).then_some(())
    }
    fn number(&mut self) -> Option<i64> {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }
    fn hms(&mut self) -> Option<i64> {
        let mut t = self.number()? * 3600;
        if self.peek() == Some(b':') {
            self.i += 1;
            t += self.number()? * 60;
            if self.peek() == Some(b':') {
                self.i += 1;
                t += self.number()?;
            }
        }
        Some(t)
    }
    fn offset(&mut self) -> Option<i64> {
        let sign = match self.peek()? {
            b'-' => {
                self.i += 1;
                -1
            }
            b'+' => {
                self.i += 1;
                1
            }
            _ => 1,
        };
        Some(sign * self.hms()?)
    }
    fn rule(&mut self) -> Option<Rule> {
        self.expect(b'M')?;
        let month = self.number()?;
        self.expect(b'.')?;
        let week = self.number()?;
        self.expect(b'.')?;
        let day = self.number()?;
        let time = if self.peek() == Some(b'/') {
            self.i += 1;
            self.hms()?
        } else {
            7200
        };
        ((1..=12).contains(&month) && (1..=5).contains(&week) && (0..=6).contains(&day)).then_some(Rule { month, week, day, time })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn central_europe() {
        let tz = Tz::parse("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        // 2026-07-01 12:00 UTC: summer time.
        assert_eq!(tz.offset_at(1782907200), 7200);
        // 2026-11-26 12:00 UTC: winter.
        assert_eq!(tz.offset_at(1795694400), 3600);
        assert!(Tz::parse("EST5EDT,M3.2.0,M11.1.0").is_some());
        assert!(Tz::parse("nonsense").is_none());
    }

    #[test]
    fn agrees_with_the_hub() {
        // Same offsets as the hub's own parser, across a few years.
        for rule in ["CET-1CEST,M3.5.0,M10.5.0/3", "EST5EDT,M3.2.0,M11.1.0", "UTC0"] {
            let ours = Tz::parse(rule).unwrap_or_else(|| panic!("{rule}"));
            let hub = pull_core::tz::TzRule::parse(rule).unwrap_or_else(|| panic!("hub refuses {rule}"));
            let mut t = 1767225600; // 2026-01-01
            while t < 1830297600 {
                assert_eq!(ours.offset_at(t), hub.offset_at(t), "{rule} at {t}");
                t += 3 * 3600 + 17;
            }
        }
    }

    #[test]
    fn every_zone_rule_parses_here_and_on_the_hub() {
        for (name, rule) in crate::zone::ZONES {
            assert!(Tz::parse(rule).is_some(), "{name}: {rule}");
            assert!(pull_core::tz::TzRule::parse(rule).is_some(), "hub refuses {name}: {rule}");
        }
        assert_eq!(crate::zone::rule("Europe/Vienna"), Some("CET-1CEST,M3.5.0,M10.5.0/3"));
        assert_eq!(crate::zone::guess("CET-1CEST,M3.5.0,M10.5.0/3"), Some("Europe/Vienna"));
        assert_eq!(crate::zone::city("America/Argentina/Buenos_Aires"), "Buenos Aires");
    }
}
