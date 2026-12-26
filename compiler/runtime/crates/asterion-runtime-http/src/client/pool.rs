//! The connections that the client keeps between requests, for each scheme, host, and port: idle connections of
//! HTTP/1.1, and connections of HTTP/2 that requests share. A connection is kept idle for at most `IDLE_TIME`, and at
//! most `IDLE_PER_ORIGIN` of HTTP/1.1 for each origin. A program cannot tell, except that it is faster.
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
use hyper::HeaderMap;
use tokio::time;

use super::connections::opening::{Connection, Leaving};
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

impl Idle {
    /// Whether it was unused for at most `oldest`, and for less than the server said that it waits.
    fn is_fresh(&self, oldest: Duration) -> bool {
        let lasts = self.connection.lasts;
        self.since.elapsed() <= lasts.map_or(oldest, |lasts| lasts.min(oldest))
    }
}

impl Idle {
    fn fits(&self, wanted: Wanted) -> bool {
        let is_new = wanted
            .since
            .is_none_or(|since| self.connection.made >= since);
        is_new && self.is_fresh(wanted.oldest)
    }
}

/// How long before the time that a server says it closes a connection the client uses it no more. A request is on its
/// way for a moment, and so is the news that the connection ended.
const EARLIER: Duration = Duration::from_secs(1);

/// How long a connection may lie unused, if the server says how long it waits for the next request, as Apache and the
/// servers of Node do: `keep-alive: timeout=5`.
pub(super) fn lasts(headers: &HeaderMap) -> Option<Duration> {
    let said = headers.get("keep-alive")?.to_str().ok()?;
    let mut said = said.split(',').filter_map(|part| part.split_once('='));
    let (_, seconds) = said.find(|(name, _)| name.trim().eq_ignore_ascii_case("timeout"))?;
    let seconds = seconds.trim().trim_matches('"').parse().ok()?;
    Some(Duration::from_secs(seconds).saturating_sub(EARLIER))
}

/// Which kept connection a request can take.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wanted {
    /// How long it was idle at most.
    pub(super) oldest: Duration,
    /// When it was made at the earliest, after another one broke: those from before can be broken too.
    pub(super) since: Option<Moment>,
}

/// The kept connections, by origin; the last one is the one used most lately.
static KEPT: Mutex<BTreeMap<Origin, Vec<Idle>>> = Mutex::new(BTreeMap::new());

/// Whether the task that closes old idle connections runs.
static SWEEPING: AtomicBool = AtomicBool::new(false);

/// A kept connection to `origin` that can take a request now, if there is one.
pub(super) async fn take_ready(origin: &Origin, wanted: Wanted) -> Option<Connection> {
    while let Some(mut connection) = take(origin, wanted) {
        // Its answer is here whole, so this waits for a thread of this program and not for the server.
        if time::timeout(COMING_BACK, connection.ready()).await == Ok(true) {
            return Some(connection);
        }
    }
    None
}

/// A kept connection to `origin`, if there is one. A connection of HTTP/2 stays kept for other requests.
fn take(origin: &Origin, wanted: Wanted) -> Option<Connection> {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let idle = kept.get_mut(origin)?;
    idle.retain(|idle| !idle.connection.is_over());
    let mut found = None;
    for place in (0..idle.len()).rev() {
        let Some(one) = idle.get(place).filter(|one| one.fits(wanted)) else {
            continue;
        };
        if !one.connection.is_shared() {
            found = Some(idle.remove(place).connection);
            break;
        }
        // One that is full stays, and the one before it is asked.
        if let Some(another) = one.connection.for_one_more() {
            let mut used = idle.remove(place);
            used.since = Moment::now();
            idle.push(used);
            found = Some(another);
            break;
        }
    }
    if idle.is_empty() {
        kept.remove(origin);
    }
    found
}

/// Keeps `connection` for later requests to `origin`: one of HTTP/2 at once, and one of HTTP/1.1 once the program read
/// the answer that it carries to its end, which it says to the value that this gives back.
pub(super) fn keep(origin: Origin, connection: Connection) -> Leaving {
    if let Some(for_others) = connection.for_others() {
        put(origin.clone(), for_others);
    }
    Leaving::of(origin, connection)
}

/// Puts a connection among the kept ones, unless there are enough. One that requests share stays there while they use it,
/// so it comes only once, and takes no place from the others.
pub(super) fn put(origin: Origin, connection: Connection) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let idle = kept.entry(origin).or_default();
    let is_over = connection.lasts == Some(Duration::ZERO);
    let has_place = if connection.is_shared() {
        !idle.iter().any(|idle| idle.connection.is_same(&connection))
    } else {
        let alone = |idle: &Vec<Idle>| {
            idle.iter()
                .filter(|one| !one.connection.is_shared())
                .count()
        };
        if alone(idle) >= IDLE_PER_ORIGIN {
            idle.retain(|idle| !idle.connection.is_over());
        }
        alone(idle) < IDLE_PER_ORIGIN
    };
    if is_over || !has_place {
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
            idle.retain(|idle| idle.is_fresh(IDLE_TIME) && !idle.connection.is_over());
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use hyper::HeaderMap;
    use hyper::header::HeaderValue;

    use super::lasts;

    // [PRG-186]
    #[test]
    fn a_server_says_how_long_it_waits_for_the_next_request() {
        let said = |text: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert("keep-alive", HeaderValue::from_static(text));
            lasts(&headers).map(|lasts| lasts.as_secs())
        };
        assert_eq!(lasts(&HeaderMap::new()), None);
        assert_eq!(said("timeout=5, max=100"), Some(4));
        assert_eq!(said("max=3,Timeout = 60"), Some(59));
        assert_eq!(said("timeout=1"), Some(0));
        assert_eq!(said("timeout=0"), Some(0));
        assert_eq!(said("timeout=soon"), None);
        assert_eq!(said("300"), None);
        assert_eq!(
            said("timeout=99999999999"),
            Some(Duration::from_secs(99_999_999_998).as_secs())
        );
    }
}
