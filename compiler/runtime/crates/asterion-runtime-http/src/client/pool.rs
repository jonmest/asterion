//! The connections that the client keeps between requests, for each scheme, host, and port: idle
//! connections of HTTP/1.1, and one connection of HTTP/2 that requests share. A connection is kept
//! idle for at most `IDLE_TIME`, and at most `IDLE_PER_ORIGIN` of HTTP/1.1 for each origin. A
//! program cannot tell, except that it is faster.

use std::collections::BTreeMap;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_io::reactor;
use tokio::time;

use super::connections::Connection;
use super::target::{Scheme, Target};

/// How long a connection is kept without a request. `fetch` of Node keeps one for 4 seconds, which
/// is less than servers usually wait (5 seconds for Node, 60 or more for most others).
const IDLE_TIME: Duration = Duration::from_secs(4);

/// How many idle connections of HTTP/1.1 are kept for each origin.
const IDLE_PER_ORIGIN: usize = 32;

/// How often idle connections that are too old are closed.
const SWEEP: Duration = Duration::from_secs(1);

/// The scheme, host, and port of a server.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Origin {
    scheme: Scheme,
    host: String,
    port: u16,
}

impl Origin {
    pub(super) fn of(target: &Target) -> Origin {
        Origin {
            scheme: target.scheme,
            host: target.host.clone(),
            port: target.port,
        }
    }
}

/// A connection that waits for a request, and since when.
struct Idle {
    connection: Connection,
    since: Instant,
}

/// The kept connections, by origin; the last one is the one used most lately.
static KEPT: Mutex<BTreeMap<Origin, Vec<Idle>>> = Mutex::new(BTreeMap::new());

/// Whether the task that closes old idle connections runs.
static SWEEPING: AtomicBool = AtomicBool::new(false);

/// A kept connection to `origin` that is still open, if there is one. A connection of HTTP/2 stays
/// kept for other requests.
pub(super) fn take(origin: &Origin) -> Option<Connection> {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let idle = kept.get_mut(origin)?;
    let mut found = None;
    while let Some(last) = idle.pop() {
        if last.since.elapsed() > IDLE_TIME || last.connection.is_closed() {
            continue;
        }
        found = Some(match last.connection {
            Connection::Http1(sender) => Connection::Http1(sender),
            Connection::Http2(sender) => {
                let shared = sender.clone();
                let since = Instant::now();
                idle.push(Idle {
                    connection: Connection::Http2(sender),
                    since,
                });
                Connection::Http2(shared)
            }
        });
        break;
    }
    if idle.is_empty() {
        kept.remove(origin);
    }
    found
}

/// Keeps `connection` for later requests to `origin`: one of HTTP/2 at once, and one of HTTP/1.1
/// once the answer that it carries was read to its end. A connection that the answer closed, or
/// that is one too many, is let go.
pub(super) fn keep(origin: Origin, connection: Connection) {
    match connection {
        Connection::Http2(sender) => {
            put(origin, Connection::Http2(sender));
        }
        Connection::Http1(mut sender) => {
            drop(reactor::tokio().spawn(async move {
                if sender.ready().await.is_ok() {
                    put(origin, Connection::Http1(sender));
                }
            }));
        }
    }
}

/// Puts a connection among the kept ones.
fn put(origin: Origin, connection: Connection) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let idle = kept.entry(origin).or_default();
    let http2 = matches!(connection, Connection::Http2(_));
    let has_http2 = idle.iter().any(|idle| {
        matches!(idle.connection, Connection::Http2(_)) && !idle.connection.is_closed()
    });
    if (http2 && has_http2) || idle.len() >= IDLE_PER_ORIGIN {
        return;
    }
    let since = Instant::now();
    idle.push(Idle { connection, since });
    drop(kept);
    if !SWEEPING.swap(true, Ordering::AcqRel) {
        drop(reactor::tokio().spawn(sweep()));
    }
}

/// Closes idle connections that are too old or closed, until none is kept.
async fn sweep() {
    loop {
        time::sleep(SWEEP).await;
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        for idle in kept.values_mut() {
            idle.retain(|idle| idle.since.elapsed() <= IDLE_TIME && !idle.connection.is_closed());
        }
        kept.retain(|_, idle| !idle.is_empty());
        if kept.is_empty() {
            SWEEPING.store(false, Ordering::Release);
            return;
        }
    }
}

/// Closes every kept connection, when `main` ends.
pub fn close_all() {
    let kept = mem::take(&mut *KEPT.lock().unwrap_or_else(PoisonError::into_inner));
    drop(kept);
}
