//! The clock, to say how long something took and to know when to look again. Nothing that is built
//! depends on it.

#![expect(
    clippy::disallowed_types,
    reason = "only the command line reads the clock, and only here (STD-12)"
)]

use std::time::{Duration, Instant};

/// A moment, to measure from.
#[derive(Clone, Copy)]
pub(crate) struct Moment(Instant);

impl Moment {
    pub(crate) fn now() -> Self {
        Self(Instant::now())
    }

    /// How long ago it was.
    pub(crate) fn passed(self) -> Duration {
        self.0.elapsed()
    }
}
