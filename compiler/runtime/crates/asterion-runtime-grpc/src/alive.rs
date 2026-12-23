//! Noticing a connection whose other side is gone without a word, and one that nobody uses.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use asterion_runtime_io::race;
use h2::{Ping, PingPong};
use tokio::time;

/// How often a server asks whether a client is there.
pub(crate) const OF_A_SERVER: Duration = Duration::from_secs(60);

/// How often a client asks whether a server is there. Servers of others end the connection of a
/// client that asks more often than every five minutes while they send nothing.
pub(crate) const OF_A_CLIENT: Duration = Duration::from_secs(310);

/// How often it is looked at whether the connection has calls.
const LOOKING: Duration = Duration::from_secs(60);

/// How long the answer may take.
const ANSWERING: Duration = Duration::from_secs(20);

/// After how many looks without a call a connection is closed: five minutes.
const UNUSED: u32 = 5;

/// How many calls of a connection are open, and whether it may be broken.
#[derive(Debug, Clone, Default)]
pub(crate) struct Open(Arc<Counted>);

#[derive(Debug, Default)]
struct Counted {
    calls: AtomicUsize,
    /// Whether the time of a call was up before anything of its answer came.
    is_doubted: AtomicBool,
}

/// A call that is open until this is dropped.
#[derive(Debug)]
pub(crate) struct Busy(Arc<Counted>);

impl Busy {
    /// Has new calls go on another connection: a machine that went away without a word looks like a
    /// slow server for many minutes.
    pub(crate) fn doubt(&self) {
        self.0.is_doubted.store(true, Ordering::Relaxed);
    }
}

impl Open {
    pub(crate) fn another(&self) -> Busy {
        self.0.calls.fetch_add(1, Ordering::Relaxed);
        Busy(Arc::clone(&self.0))
    }

    pub(crate) fn count(&self) -> usize {
        self.0.calls.load(Ordering::Relaxed)
    }

    pub(crate) fn is_doubted(&self) -> bool {
        self.0.is_doubted.load(Ordering::Relaxed)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.calls.fetch_sub(1, Ordering::Relaxed);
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

/// Ends when the connection of `pings` should end, whose other side is asked every `asking`.
pub(crate) async fn over(pings: Option<PingPong>, open: &Open, asking: Duration) -> Over {
    let gone = race::unless(gone(pings, asking), unused(open)).await;
    gone.map_or(Over::Unused, |()| Over::Gone)
}

/// Ends when the other side does not answer.
async fn gone(mut pings: Option<PingPong>, asking: Duration) {
    loop {
        time::sleep(asking).await;
        if let Some(pings) = &mut pings {
            let answer = time::timeout(ANSWERING, pings.ping(Ping::opaque())).await;
            if !matches!(answer, Ok(Ok(_))) {
                return;
            }
        }
    }
}

/// Ends when the connection had no call for a while, or when it has none and gets none any more.
async fn unused(open: &Open) {
    let mut looks = 0;
    while looks < UNUSED {
        time::sleep(LOOKING).await;
        looks = match open.count() {
            0 if open.is_doubted() => UNUSED,
            0 => looks + 1,
            _ => 0,
        };
    }
}
