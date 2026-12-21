//! The order of the bags on the Beans list, in two groups, so the web, the
//! app and the hub can show them the same way.
//!
//! - **Open**: bags with a shot, the one pulled last first (the bag in the
//!   hopper on top), like the hub carousel's history.
//! - **Up next**: bags without a shot, the readiest first: in their window
//!   (fewest days left first), then resting (ready soonest first), then in
//!   the freezer, then past their best, then bags without a roast date or
//!   window (added last first).
//! - **Finished**: archived bags, after both, the one finished last first
//!   (then by last pull, latest first).
//!
//! Ties: roast date (older first, none last), then name.
//!
//! The web's Beans list counts a filter brew as use too (`shots` is then
//! shots + brews, `last_pulled_at` the latest of either); the hub and its
//! carousel go by shots only.

use std::cmp::Ordering;

use crate::roast::Rest;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Open,
    UpNext,
    Finished,
}

/// What the order needs to know about a bag.
#[derive(Debug, Clone)]
pub struct Bag<'a> {
    /// When it was finished (unix s); None while in use.
    pub archived_at: Option<i64>,
    pub shots: i64,
    /// The latest shot's start (unix s).
    pub last_pulled_at: Option<i64>,
    /// Where it is in its resting window today; None without a roast date
    /// or a window.
    pub rest: Option<Rest>,
    /// "2026-11-16".
    pub roast_date: Option<&'a str>,
    pub created_at: i64,
    pub name: &'a str,
}

impl Bag<'_> {
    pub fn group(&self) -> Group {
        if self.archived_at.is_some() {
            Group::Finished
        } else if self.shots > 0 {
            Group::Open
        } else {
            Group::UpNext
        }
    }
}

/// Up next's readiness: (rank, then smaller first).
fn readiness(b: &Bag) -> (u8, i64) {
    match b.rest {
        Some(Rest::Window { days_left }) => (0, days_left),
        Some(Rest::Resting { ready_in }) => (1, ready_in),
        Some(Rest::Frozen) => (2, 0),
        Some(Rest::Past { days }) => (3, days),
        // Added last first.
        None => (4, -b.created_at),
    }
}

fn ties(a: &Bag, b: &Bag) -> Ordering {
    let roast = match (a.roast_date, b.roast_date) {
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    };
    roast.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
}

/// The list's order.
pub fn compare(a: &Bag, b: &Bag) -> Ordering {
    a.group().cmp(&b.group()).then_with(|| match a.group() {
        Group::Open => b.last_pulled_at.cmp(&a.last_pulled_at).then_with(|| ties(a, b)),
        Group::UpNext => readiness(a).cmp(&readiness(b)).then_with(|| ties(a, b)),
        Group::Finished => b
            .archived_at
            .cmp(&a.archived_at)
            .then_with(|| b.last_pulled_at.cmp(&a.last_pulled_at))
            .then_with(|| ties(a, b)),
    })
}

/// Sorts `items` into the list's order (stable).
pub fn sort<T>(items: &mut [T], key: impl Fn(&T) -> Bag<'_>) {
    items.sort_by(|a, b| compare(&key(a), &key(b)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bag(name: &'static str) -> Bag<'static> {
        Bag { archived_at: None, shots: 0, last_pulled_at: None, rest: None, roast_date: None, created_at: 0, name }
    }
    fn names<'a>(v: &[Bag<'a>]) -> Vec<&'a str> {
        v.iter().map(|b| b.name).collect()
    }

    #[test]
    fn open_by_last_pull_then_up_next_by_readiness() {
        let mut v = vec![
            Bag { rest: Some(Rest::Resting { ready_in: 5 }), ..bag("resting5") },
            Bag { shots: 3, last_pulled_at: Some(100), ..bag("open-older") },
            Bag { rest: Some(Rest::Past { days: 2 }), ..bag("past") },
            Bag { created_at: 10, ..bag("undated-old") },
            Bag { rest: Some(Rest::Window { days_left: 6 }), ..bag("window6") },
            Bag { shots: 1, last_pulled_at: Some(200), ..bag("hopper") },
            Bag { rest: Some(Rest::Resting { ready_in: 1 }), ..bag("resting1") },
            Bag { created_at: 20, ..bag("undated-new") },
            Bag { rest: Some(Rest::Window { days_left: 2 }), ..bag("window2") },
            Bag { rest: Some(Rest::Frozen), ..bag("frozen") },
        ];
        sort(&mut v, |b| b.clone());
        assert_eq!(
            names(&v),
            ["hopper", "open-older", "window2", "window6", "resting1", "resting5", "frozen", "past", "undated-new", "undated-old"]
        );
        assert_eq!(v[0].group(), Group::Open);
        assert_eq!(v[2].group(), Group::UpNext);
    }

    #[test]
    fn ties_by_roast_date_then_name() {
        let w = Some(Rest::Window { days_left: 3 });
        let mut v = vec![
            Bag { rest: w, roast_date: Some("2026-11-20"), ..bag("b") },
            Bag { rest: w, roast_date: None, ..bag("a") },
            Bag { rest: w, roast_date: Some("2026-11-16"), ..bag("z") },
            Bag { rest: w, roast_date: Some("2026-11-20"), ..bag("A2") },
        ];
        sort(&mut v, |b| b.clone());
        assert_eq!(names(&v), ["z", "A2", "b", "a"]);
        // Open ties the same way.
        let mut o = vec![
            Bag { shots: 1, last_pulled_at: Some(5), roast_date: Some("2026-11-20"), ..bag("y") },
            Bag { shots: 1, last_pulled_at: Some(5), roast_date: Some("2026-11-10"), ..bag("x") },
        ];
        sort(&mut o, |b| b.clone());
        assert_eq!(names(&o), ["x", "y"]);
    }

    #[test]
    fn finished_last_newest_finish_first() {
        let mut v = vec![
            Bag { archived_at: Some(50), shots: 9, last_pulled_at: Some(40), ..bag("fin-old") },
            Bag { rest: Some(Rest::Resting { ready_in: 4 }), ..bag("new") },
            Bag { archived_at: Some(90), ..bag("fin-new") },
            Bag { shots: 1, last_pulled_at: Some(1), ..bag("open") },
            Bag { archived_at: Some(50), shots: 2, last_pulled_at: Some(45), ..bag("fin-same-later-pull") },
        ];
        sort(&mut v, |b| b.clone());
        assert_eq!(names(&v), ["open", "new", "fin-new", "fin-same-later-pull", "fin-old"]);
        assert_eq!(v[2].group(), Group::Finished);
    }
}
