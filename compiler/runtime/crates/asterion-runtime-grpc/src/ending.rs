//! How the servers end when the system asks the program to stop (PRG-237): they take no more
//! connections, their clients hear that they should begin no more calls, and the calls that run have
//! some time to end.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_io::ending::{self, End, Taken};
use asterion_runtime_io::notices::{Notice, Notices};
use asterion_runtime_io::reactor;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time;

/// How long nothing is said about a wait for them.
const QUIET: Duration = Duration::from_millis(500);

/// What the connections of a server have to know of its end, and how many are open.
pub(crate) struct Ending {
    pub(crate) end: End,
    open: watch::Sender<usize>,
    /// How long the calls that run may take to end.
    limit: Duration,
    address: String,
    notices: Arc<Notices>,
}

/// The servers that listen, and whether the program ends.
static ALL: Mutex<Vec<Arc<Ending>>> = Mutex::new(Vec::new());
static IS_ENDING: AtomicBool = AtomicBool::new(false);

fn all() -> MutexGuard<'static, Vec<Arc<Ending>>> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// That of a new server at `address`, whose calls have up to `limit` to end.
pub(crate) fn of_server(address: &str, limit: Duration, notices: &Arc<Notices>) -> Arc<Ending> {
    let ending = Arc::new(Ending {
        end: End::default(),
        open: watch::Sender::new(0),
        limit,
        address: address.to_owned(),
        notices: Arc::clone(notices),
    });
    all().push(Arc::clone(&ending));
    if IS_ENDING.load(Ordering::SeqCst) {
        ending.end.begin();
    }
    ending
}

/// Forgets a server that was stopped.
pub(crate) fn forget(ending: &Arc<Ending>) {
    all().retain(|known| !Arc::ptr_eq(known, ending));
}

/// Counts a connection as open until the result is dropped.
pub(crate) fn opened(ending: &Arc<Ending>) -> Open {
    ending.open.send_modify(|open| *open += 1);
    Open(Arc::clone(ending))
}

/// Closes the listener of a server, and gives back the connections that the system took for it and nobody has yet, each
/// counted as open.
pub(crate) fn last_connections(server: &Arc<Ending>, listener: TcpListener) -> Vec<(Taken, Open)> {
    let last = ending::last_connections(listener).into_iter();
    let last = last.map(|one| (one, opened(server))).collect();
    server.end.has_left();
    last
}

/// A connection that is open.
pub(crate) struct Open(Arc<Ending>);

impl Drop for Open {
    fn drop(&mut self) {
        let closed = |open: &mut usize| *open = open.saturating_sub(1);
        self.0.open.send_modify(closed);
    }
}

/// Has all servers take no more calls, and waits until those that run have ended, for at most
/// the longest time that one of them has.
/// What still runs then is cancelled with `main`. Gives back at once if no server listens. Called on a
/// thread that runs no tasks.
pub fn finish() {
    IS_ENDING.store(true, Ordering::SeqCst);
    let servers = all().clone();
    if servers.is_empty() {
        return;
    }
    let ends: Vec<&End> = servers.iter().map(|server| &server.end).collect();
    ending::ask(&ends);
    let limit = servers.iter().map(|server| server.limit).max();
    let limit = limit.unwrap_or_default();
    if closed_within(&servers, limit.min(QUIET)) || limit <= QUIET {
        return;
    }
    for server in &servers {
        say_that_it_waits(server);
    }
    closed_within(&servers, limit.saturating_sub(QUIET));
}

/// Says that a server waits for calls, if it does.
fn say_that_it_waits(server: &Ending) {
    let open = *server.open.borrow();
    if open > 0 {
        let message = "calls still run, and the program stops when they have ended";
        let notice = Notice::info("", message).with("address", &*server.address);
        let notice = notice.with("connections", open);
        server
            .notices
            .say(notice.with("seconds", server.limit.as_secs()));
    }
}

/// Waits until no connection of the servers is open, for at most `limit`, and says whether that is so.
fn closed_within(servers: &[Arc<Ending>], limit: Duration) -> bool {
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
