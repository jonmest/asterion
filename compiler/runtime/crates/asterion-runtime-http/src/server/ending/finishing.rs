//! How the servers end when the system asks the program to stop (PRG-18): they take no more
//! connections, and the requests that run have some time to end. A connection without a request is
//! closed at once, unless it began just now. An answer that has no end of its own, as that of a web socket or of events over
//! time, is stopped at once as well: its client connects again.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_io::ending::{self, End};
use asterion_runtime_io::notices::{Notice, Notices};
use asterion_runtime_io::reactor;
use tokio::sync::watch;
use tokio::time;

use super::super::answers::GOES_ON;
use super::super::servers;
use super::gone::Gone;
use crate::shapes::{self, Settings};

/// How long nothing is said about a wait for them.
const QUIET: Duration = Duration::from_millis(500);

/// Whether the servers end.
static ENDING: AtomicBool = AtomicBool::new(false);

/// The requests whose answers have no end of their own, by their number.
static ENDLESS: Mutex<BTreeMap<u64, Arc<Gone>>> = Mutex::new(BTreeMap::new());

fn endless() -> MutexGuard<'static, BTreeMap<u64, Arc<Gone>>> {
    ENDLESS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the connections of a server have to know of its end, and how many are open.
pub(crate) struct Finishing {
    address: String,
    notices: Arc<Notices>,
    /// How long a connection may be open without a request.
    idle: Duration,
    /// How long the requests that run may take to end.
    limit: Duration,
    end: End,
    open: watch::Sender<usize>,
}

impl Finishing {
    /// That of a server with these settings that listens at `address`.
    pub(crate) fn new(address: &str, settings: &Settings) -> Finishing {
        let finishing = Finishing {
            address: address.to_owned(),
            notices: Arc::clone(&settings.notices),
            idle: settings.idle,
            limit: settings.ends_within,
            end: End::default(),
            open: watch::Sender::new(0),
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

    /// The end of the server.
    pub(crate) fn end(&self) -> &End {
        &self.end
    }

    /// Says that the server waits for requests, if it does.
    fn say_that_it_waits(&self) {
        let open = *self.open.borrow();
        if open > 0 {
            let message = "requests still run, and the program stops when they have ended";
            let notice = Notice::info("", message).with("address", &*self.address);
            let notice = notice.with("connections", open);
            self.notices
                .say(notice.with("seconds", self.limit.as_secs()));
        }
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

/// Whether an answer with this status and this array of `Header` has no end of its own.
pub(crate) fn is_endless(status: u64, headers: u64) -> bool {
    status == GOES_ON || shapes::has_event_stream(headers)
}

/// Notes a request whose answer has no end of its own. If the servers end, it does as well.
pub(crate) fn begins(number: u64, gone: &Arc<Gone>) {
    if !gone.has_task() {
        return;
    }
    gone.is_endless.store(true, Ordering::SeqCst);
    endless().insert(number, Arc::clone(gone));
    if ENDING.load(Ordering::SeqCst) {
        gone.stop();
    }
}

/// Forgets the request `number`, whose function ended. Nearly all answers have an end, and those leave the table alone.
pub(crate) fn ended(number: u64, gone: &Gone) {
    if gone.is_endless.load(Ordering::SeqCst) {
        endless().remove(&number);
    }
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
    for server in &finishing {
        server.say_that_it_waits();
    }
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
    use asterion_runtime_objects::objects;
    use hyper::HeaderMap;
    use hyper::header::HeaderValue;

    use super::is_endless;
    use crate::shapes::headers_of_map;

    // [PRG-18]
    #[test]
    fn web_sockets_and_events_have_no_end_of_their_own() {
        let kind = |value: &'static str| {
            let mut map = HeaderMap::new();
            map.insert("content-type", HeaderValue::from_static(value));
            headers_of_map(&map, None)
        };
        let empty = headers_of_map(&HeaderMap::new(), None);
        assert!(is_endless(101, empty));
        let events = kind("text/event-stream; charset=utf-8");
        let plain = kind("text/plain");
        assert!(is_endless(200, events));
        assert!(!is_endless(200, plain));
        assert!(!is_endless(200, empty));
        objects::release(empty);
        objects::release(events);
        objects::release(plain);
    }
}
