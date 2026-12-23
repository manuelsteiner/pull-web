//! PULL's domain: ids, units, how a shot started and ended, and the rules
//! that don't need a database (defaults, versions, matching). No IO, no
//! framework types.
#![forbid(unsafe_code)]

pub mod bean;
pub mod brew;
pub mod care;
pub mod curve;
pub mod firmware;
pub mod flavour;
pub mod id;
pub mod lineup;
pub mod pictures;
pub mod roast;
pub mod rules;
pub mod scopes;
pub mod shot;
pub mod tz;
mod zones;

pub use id::{is_id, new_id, new_token, token_hash};
pub use shot::{Ended, Rating, Source, StoppedBy};

/// Seconds since the Unix epoch.
pub type Unix = i64;

/// Why a value was refused. The message is safe to show to the client.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct Invalid(pub String);

impl Invalid {
    pub fn new(msg: impl Into<String>) -> Self {
        Invalid(msg.into())
    }
}

/// A time zone people pick: an IANA name and its POSIX rule.
pub mod zone {
    pub use crate::zones::ZONES;

    /// The POSIX rule for an IANA zone name.
    pub fn rule(name: &str) -> Option<&'static str> {
        ZONES.iter().find(|(n, _)| *n == name).map(|(_, r)| *r)
    }

    /// The IANA name for a rule, if exactly one city is the natural match
    /// (used to show an old rule-only setting as a city).
    pub fn guess(rule: &str) -> Option<&'static str> {
        const PREFERRED: &[&str] = &["Europe/Vienna", "Europe/Berlin", "Europe/London", "America/New_York", "UTC"];
        PREFERRED.iter().copied().find(|n| self::rule(n) == Some(rule)).or_else(|| ZONES.iter().find(|(_, r)| *r == rule).map(|(n, _)| *n))
    }

    /// "Vienna" from "Europe/Vienna", "Buenos Aires" from "America/Argentina/Buenos_Aires".
    pub fn city(name: &str) -> String {
        name.rsplit('/').next().unwrap_or(name).replace('_', " ")
    }

    /// "Europe" from "Europe/Vienna".
    pub fn region(name: &str) -> &str {
        name.split('/').next().unwrap_or("")
    }
}
