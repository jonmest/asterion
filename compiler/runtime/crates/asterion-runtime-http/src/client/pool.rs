//! The connections that the client keeps between requests, for each scheme, host, and port: idle
//! connections of HTTP/1.1, and one connection of HTTP/2 that requests share. A connection is kept
//! idle for at most `IDLE_TIME`, and at most `IDLE_PER_ORIGIN` of HTTP/1.1 for each origin. A
//! program cannot tell, except that it is faster.
//!
//! A connection of HTTP/1.1 comes back from a task of its own, a moment after the program read the answer to its end.
//! A request that is sent in this moment waits for it, so that a program that asks one thing after the other uses
//! one connection, also on a busy machine.

use std::collections::BTreeMap;
use std::mem;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_io::reactor;
use tokio::sync::Notify;
use tokio::time;

use super::connections::{Connection, Leaving};
use super::proxies::Proxy;
use super::target::{Scheme, Target};
use super::tls::Identity;

/// How long a connection is kept without a request. Most servers wait for 60 seconds or more.
const IDLE_TIME: Duration = Duration::from_secs(50);

/// How long a connection was idle at most for a request that must not be sent twice. If the server closes it in the
/// same moment, nobody knows whether it took the request. Some servers close one after 5 seconds.
const FRESH: Duration = Duration::from_secs(4);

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
    since: Instant,
}

/// The kept connections, by origin; the last one is the one used most lately.
static KEPT: Mutex<BTreeMap<Origin, Vec<Idle>>> = Mutex::new(BTreeMap::new());

/// How many connections come back in a moment, by origin.
static COMING: Mutex<BTreeMap<Origin, usize>> = Mutex::new(BTreeMap::new());

/// Told each time that one came back, or that it did not.
static CAME: Notify = Notify::const_new();

/// A connection that carries an answer. It comes back when the answer was read to its end.
pub(super) struct Coming {
    origin: Origin,
    /// Whether it was counted, and whether it came back.
    state: Arc<(AtomicBool, AtomicBool)>,
}

impl Coming {
    /// The answer was read to its end.
    pub(super) fn begins(&self) {
        let (is_counted, is_back) = &*self.state;
        let mut coming = COMING.lock().unwrap_or_else(PoisonError::into_inner);
        if !is_back.load(Ordering::SeqCst) && !is_counted.swap(true, Ordering::SeqCst) {
            *coming.entry(self.origin.clone()).or_default() += 1;
        }
    }

    /// The connection is among the kept ones now, or closed.
    fn ends(&self) {
        let (is_counted, is_back) = &*self.state;
        let mut coming = COMING.lock().unwrap_or_else(PoisonError::into_inner);
        is_back.store(true, Ordering::SeqCst);
        if is_counted.load(Ordering::SeqCst)
            && let Some(count) = coming.get_mut(&self.origin)
        {
            *count = count.saturating_sub(1);
            if *count == 0 {
                coming.remove(&self.origin);
            }
        }
        drop(coming);
        CAME.notify_waiters();
    }
}

/// `take`, which first waits for a moment for a connection that comes back, if one does.
pub(super) async fn take_soon(origin: &Origin, may_repeat: bool) -> Option<Connection> {
    let found = async {
        loop {
            let came = CAME.notified();
            let taken = take(origin, may_repeat);
            let is_coming = || {
                let coming = COMING.lock().unwrap_or_else(PoisonError::into_inner);
                coming.contains_key(origin)
            };
            if taken.is_some() || !is_coming() {
                return taken;
            }
            came.await;
        }
    };
    time::timeout(COMING_BACK, found).await.ok().flatten()
}

/// Whether the task that closes old idle connections runs.
static SWEEPING: AtomicBool = AtomicBool::new(false);

/// A kept connection to `origin` that is still open, if there is one. A connection of HTTP/2 stays
/// kept for other requests.
fn take(origin: &Origin, may_repeat: bool) -> Option<Connection> {
    let oldest = if may_repeat { IDLE_TIME } else { FRESH };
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
                let since = Instant::now();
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

/// Keeps `connection` for later requests to `origin`: one of HTTP/2 at once, and one of HTTP/1.1
/// once the answer that it carries was read to its end. A connection that the answer closed, or
/// that is one too many, is let go. `leaving` closes it until then.
pub(super) fn keep(origin: Origin, connection: Connection, leaving: Leaving) {
    if connection.shared().is_some() {
        put(origin, connection);
        return;
    }
    let mut connection = connection;
    let state = Arc::default();
    let coming = Coming {
        origin: origin.clone(),
        state: Arc::clone(&state),
    };
    leaving.tell(Coming {
        origin: origin.clone(),
        state,
    });
    drop(reactor::tokio().spawn(async move {
        if connection.ready().await {
            leaving.is_done();
            put(origin, connection);
        }
        coming.ends();
    }));
}

/// Puts a connection among the kept ones.
fn put(origin: Origin, connection: Connection) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let idle = kept.entry(origin).or_default();
    let shared = connection.shared().is_some();
    let has_shared = idle
        .iter()
        .any(|idle| idle.connection.shared().is_some() && !idle.connection.is_closed());
    if (shared && has_shared) || idle.len() >= IDLE_PER_ORIGIN {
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
