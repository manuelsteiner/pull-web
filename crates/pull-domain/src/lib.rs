//! PULL's domain: ids, units, how a shot started and ended, and the rules
//! that don't need a database (defaults, versions, matching). No IO, no
//! framework types.
#![forbid(unsafe_code)]

pub mod id;
pub mod rules;
pub mod shot;
pub mod tz;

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
