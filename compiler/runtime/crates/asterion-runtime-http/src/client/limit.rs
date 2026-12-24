//! How long a request of the client may take.

use std::future::Future;
use std::time::{Duration, Instant};

use tokio::time;

use crate::problems::HttpProblem;

/// How long a request may take.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Limit {
    None,
    /// Until all of the answer is there, from a moment on that comes later for a request in parts.
    Whole(Duration, Instant),
    /// Until the answer begins, and then until each of its parts.
    Each(Duration),
}

impl Limit {
    /// How long it is, or `None` for one that has no end.
    pub(crate) fn length(self) -> Option<Duration> {
        match self {
            Limit::None => None,
            Limit::Whole(within, _) | Limit::Each(within) => Some(within),
        }
    }

    /// The same limit, for a request whose body was sent now.
    pub(crate) fn begun_now(self) -> Limit {
        match self {
            Limit::Whole(within, _) => Limit::Whole(within, Instant::now()),
            Limit::None | Limit::Each(_) => self,
        }
    }

    /// Runs `work` for as long as is left.
    pub(crate) async fn of<T>(
        self,
        work: impl Future<Output = Result<T, HttpProblem>>,
    ) -> Result<T, HttpProblem> {
        let left = match self {
            Limit::None => return work.await,
            Limit::Whole(within, begun) => within.saturating_sub(begun.elapsed()),
            Limit::Each(within) => within,
        };
        time::timeout(left, work)
            .await
            .unwrap_or(Err(HttpProblem::TimedOut))
    }
}
