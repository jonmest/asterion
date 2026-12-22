//! Noticing a connection whose other side is gone without a word, and one that nobody uses.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use h2::{Ping, PingPong};
use tokio::time;

/// How often a side asks whether the other one is there.
const ASKING: Duration = Duration::from_secs(60);

/// How long the answer may take.
const ANSWERING: Duration = Duration::from_secs(20);

/// After how many questions without a call a connection is closed: five minutes.
const UNUSED: u32 = 5;

/// How many calls of a connection are open.
#[derive(Debug, Clone, Default)]
pub(crate) struct Open(Arc<AtomicUsize>);

/// A call that is open until this is dropped.
#[derive(Debug)]
pub(crate) struct Busy(Arc<AtomicUsize>);

impl Open {
    pub(crate) fn another(&self) -> Busy {
        self.0.fetch_add(1, Ordering::Relaxed);
        Busy(Arc::clone(&self.0))
    }

    pub(crate) fn count(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Why a connection should end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    /// The other side does not answer.
    Gone,
    /// It had no call for a while.
    Unused,
}

/// Ends when the connection of `pings` should end.
pub(crate) async fn over(pings: Option<PingPong>, open: &Open) -> Over {
    let mut unused = 0;
    let mut pings = pings;
    loop {
        time::sleep(ASKING).await;
        if let Some(pings) = &mut pings {
            let answer = time::timeout(ANSWERING, pings.ping(Ping::opaque())).await;
            if !matches!(answer, Ok(Ok(_))) {
                return Over::Gone;
            }
        }
        unused = if open.count() == 0 { unused + 1 } else { 0 };
        if unused >= UNUSED {
            return Over::Unused;
        }
    }
}
