//! How the servers end when the system asks the program to stop (PRG-18): they take no more
//! connections, and the requests that run have some time to end. A connection without a request is
//! closed at once, unless it began just now. An answer that has no end of its own, as that of a web socket or of events over
//! time, is stopped at once as well: its client connects again.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_io::ending::{self, End};
use asterion_runtime_io::reactor;
use asterion_runtime_panics::console;
use tokio::sync::watch;
use tokio::time;

use super::super::answers::GOES_ON;
use super::super::servers;
use super::gone::Gone;
use crate::shapes::Header;

/// How long nothing is said about a wait for them.
const QUIET: Duration = Duration::from_millis(500);

/// Whether the servers end.
static ENDING: AtomicBool = AtomicBool::new(false);

/// The requests whose answers have no end of their own, by their number.
static ENDLESS: Mutex<BTreeMap<u64, Arc<Gone>>> = Mutex::new(BTreeMap::new());

fn endless() -> MutexGuard<'static, BTreeMap<u64, Arc<Gone>>> {
    ENDLESS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether somebody waits for a connection of a server that has no room for more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Crowd {
    Nobody,
    Waits,
}

/// What the connections of a server have to know of its end, and how many are open.
pub(crate) struct Finishing {
    /// How long a connection may be open without a request.
    idle: Duration,
    /// How long the requests that run may take to end.
    limit: Duration,
    end: End,
    open: watch::Sender<usize>,
    /// Whether somebody waits because as many connections are open as may be.
    is_crowded: AtomicBool,
}

impl Finishing {
    pub(crate) fn new(idle: Duration, limit: Duration) -> Finishing {
        let finishing = Finishing {
            idle,
            limit,
            end: End::default(),
            open: watch::Sender::new(0),
            is_crowded: AtomicBool::new(false),
        };
        if ENDING.load(Ordering::SeqCst) {
            finishing.end.begin();
        }
        finishing
    }

    /// How long a connection may be open without a request.
    pub(crate) fn idle(&self) -> Duration {
        self.idle
    }

    /// Says whether somebody waits for a connection.
    pub(crate) fn crowd(&self, crowd: Crowd) {
        self.is_crowded
            .store(crowd == Crowd::Waits, Ordering::Relaxed);
    }

    /// Whether somebody waits for a connection, so that none is kept after its answer.
    pub(crate) fn is_crowded(&self) -> bool {
        self.is_crowded.load(Ordering::Relaxed)
    }

    /// The end of the server.
    pub(crate) fn end(&self) -> &End {
        &self.end
    }

    /// Ends when a connection that began at `since` takes no more requests.
    pub(crate) async fn asked_on(&self, since: Instant, is_unused: impl Fn() -> bool) {
        self.end.asked_on(since, is_unused).await;
    }

    /// Counts a connection as open until the result is dropped.
    pub(crate) fn opened(self: &Arc<Finishing>) -> Open {
        self.open.send_modify(|open| *open += 1);
        Open(Arc::clone(self))
    }
}

/// A connection that is open.
pub(crate) struct Open(Arc<Finishing>);

impl Drop for Open {
    fn drop(&mut self) {
        let closed = |open: &mut usize| *open = open.saturating_sub(1);
        self.0.open.send_modify(closed);
    }
}

/// Whether an answer with this status and these headers has no end of its own.
pub(crate) fn is_endless(status: u64, headers: &[Header]) -> bool {
    let is_events = |header: &Header| {
        header.name.eq_ignore_ascii_case("content-type")
            && header.value.trim_start().starts_with("text/event-stream")
    };
    status == GOES_ON || headers.iter().any(is_events)
}

/// Notes a request whose answer has no end of its own. If the servers end, it does as well.
pub(crate) fn begins(number: u64, gone: &Arc<Gone>) {
    if !gone.has_task() {
        return;
    }
    endless().insert(number, Arc::clone(gone));
    if ENDING.load(Ordering::SeqCst) {
        gone.stop();
    }
}

/// Forgets the request `number`, whose function ended.
pub(crate) fn ended(number: u64) {
    endless().remove(&number);
}

/// Has all servers take no more connections, and waits until the requests that run have ended, for at
/// most as long as the most patient server says. What still runs then is cancelled with `main`. Gives back at once if no server
/// listens. Called on a thread that runs no tasks.
pub fn finish() {
    let finishing = servers::finishing();
    if finishing.is_empty() {
        return;
    }
    ENDING.store(true, Ordering::SeqCst);
    let ends: Vec<&End> = finishing.iter().map(|server| &server.end).collect();
    ending::ask(&ends);
    let stopped: Vec<Arc<Gone>> = endless().values().map(Arc::clone).collect();
    for request in stopped {
        request.stop();
    }
    let limits = finishing.iter().map(|server| server.limit);
    let limit = limits.max().unwrap_or_default();
    if closed_within(&finishing, limit.min(QUIET)) || limit <= QUIET {
        return;
    }
    let open: usize = finishing.iter().map(|server| *server.open.borrow()).sum();
    let connections = if open == 1 {
        "1 connection".to_owned()
    } else {
        format!("{open} connections")
    };
    let line = format!(
        "stopping: the requests of {connections} still run, and have {} seconds to end",
        limit.as_secs()
    );
    console::print_error_line(line.as_bytes());
    closed_within(&finishing, limit.saturating_sub(QUIET));
}

/// Waits until no connection of the servers is open, for at most `limit`, and says whether that is so.
fn closed_within(servers: &[Arc<Finishing>], limit: Duration) -> bool {
    let closed = async {
        for server in servers {
            let mut open = server.open.subscribe();
            // The sender is in `server`, so this only ends when the number is 0.
            open.wait_for(|open| *open == 0).await.ok();
        }
    };
    let waited = reactor::tokio().block_on(async { time::timeout(limit, closed).await });
    waited.is_ok()
}

#[cfg(test)]
mod tests {
    use super::is_endless;
    use crate::shapes::Header;

    // [PRG-18]
    #[test]
    fn web_sockets_and_events_have_no_end_of_their_own() {
        let kind = |value: &str| {
            vec![Header {
                name: "Content-Type".to_owned(),
                value: value.to_owned(),
            }]
        };
        assert!(is_endless(101, &[]));
        assert!(is_endless(200, &kind("text/event-stream; charset=utf-8")));
        assert!(!is_endless(200, &kind("text/plain")));
        assert!(!is_endless(200, &[]));
    }
}
