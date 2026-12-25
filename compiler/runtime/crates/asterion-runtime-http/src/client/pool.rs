//! The connections that the client keeps between requests, for each scheme, host, and port: idle
//! connections of HTTP/1.1, and one connection of HTTP/2 that requests share. A connection is kept
//! idle for at most `IDLE_TIME`, and at most `IDLE_PER_ORIGIN` of HTTP/1.1 for each origin. A
//! program cannot tell, except that it is faster.
//!
//! A connection of HTTP/1.1 comes back when the program read the answer to its end. The thread that runs the connection
//! may need another moment, for which the next request waits, so that a program that asks one thing after the other
//! uses one connection, also on a busy machine.

use std::collections::BTreeMap;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::reactor;
use tokio::time;

use super::connections::{Connection, Leaving};
use super::proxies::Proxy;
use super::target::{Scheme, Target};
use super::tls::Identity;

/// How long a connection is kept without a request. Most servers wait for 60 seconds or more.
pub(super) const IDLE_TIME: Duration = Duration::from_secs(50);

/// How long a connection was idle at most for a request that must not be sent twice. If the server closes it in the
/// same moment, nobody knows whether it took the request. Some servers close one after 5 seconds.
pub(super) const FRESH: Duration = Duration::from_secs(4);

/// How long a request waits for a connection that comes back.
const COMING_BACK: Duration = Duration::from_millis(20);

/// How many idle connections of HTTP/1.1 are kept for each origin.
const IDLE_PER_ORIGIN: usize = 32;

/// How often idle connections that are too old are closed.
const SWEEP: Duration = Duration::from_secs(1);

/// The scheme, host, and port of a server, and the certificate that the client presents to it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Origin {
    scheme: Scheme,
    host: String,
    port: u16,
    /// The number of the certificate that the client presents and of the roots that it trusts, or 0.
    identity: u64,
    proxy: Option<Arc<Proxy>>,
}

impl Origin {
    pub(super) fn of(target: &Target) -> Origin {
        Origin {
            scheme: target.scheme,
            host: target.host.clone(),
            port: target.port,
            identity: target.identity.as_ref().map_or(0, Identity::number),
            proxy: target.proxy.clone(),
        }
    }
}

/// A connection that waits for a request, and since when.
struct Idle {
    connection: Connection,
    since: Moment,
}

/// The kept connections, by origin; the last one is the one used most lately.
static KEPT: Mutex<BTreeMap<Origin, Vec<Idle>>> = Mutex::new(BTreeMap::new());

/// Whether the task that closes old idle connections runs.
static SWEEPING: AtomicBool = AtomicBool::new(false);

/// A kept connection to `origin` that can take a request now and was idle for at most `oldest`, if there is one.
pub(super) async fn take_ready(origin: &Origin, oldest: Duration) -> Option<Connection> {
    while let Some(mut connection) = take(origin, oldest) {
        // Its answer is here whole, so this waits for a thread of this program and not for the server.
        if time::timeout(COMING_BACK, connection.ready()).await == Ok(true) {
            return Some(connection);
        }
    }
    None
}

/// A kept connection to `origin` that was idle for at most `oldest`, if there is one. A connection of HTTP/2 stays kept
/// for other requests.
fn take(origin: &Origin, oldest: Duration) -> Option<Connection> {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let idle = kept.get_mut(origin)?;
    let mut found = None;
    while let Some(last) = idle.pop() {
        if last.connection.is_closed() {
            continue;
        }
        if last.since.elapsed() > oldest {
            // The others are older.
            idle.push(last);
            break;
        }
        match last.connection.shared() {
            Some(shared) => {
                let since = Moment::now();
                let connection = last.connection;
                idle.push(Idle { connection, since });
                found = Some(shared);
            }
            None => found = Some(last.connection),
        }
        break;
    }
    if idle.is_empty() {
        kept.remove(origin);
    }
    found
}

/// Keeps `connection` for later requests to `origin`: one of HTTP/2 at once, and one of HTTP/1.1 once the program read
/// the answer that it carries to its end, which it says to the value that this gives back.
pub(super) fn keep(origin: Origin, connection: Connection) -> Leaving {
    if connection.shared().is_some() {
        put(origin, connection);
        return Leaving::none();
    }
    Leaving::of(origin, connection)
}

/// Puts a connection among the kept ones, unless there are enough.
pub(super) fn put(origin: Origin, connection: Connection) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let idle = kept.entry(origin).or_default();
    let shared = connection.shared().is_some();
    let has_shared = idle
        .iter()
        .any(|idle| idle.connection.shared().is_some() && !idle.connection.is_closed());
    if idle.len() >= IDLE_PER_ORIGIN {
        idle.retain(|idle| !idle.connection.is_closed());
    }
    if (shared && has_shared) || idle.len() >= IDLE_PER_ORIGIN {
        return;
    }
    let since = Moment::now();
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
