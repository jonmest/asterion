//! The connections of the client, which calls to the same server share. A call gets a place on one of them, and waits
//! for one behind those that came before it, if the server allows no more calls at once.
//!
//! A connection is made in a task of its own. So a call with less time than that takes leaves nothing undone: the calls
//! after it find the connection. If it cannot be made, all calls that waited for it hear why, and not one after the
//! other.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use asterion_runtime_http::shared::{Address, Heard, Ride, Together};
use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::{race, reactor};
use bytes::Bytes;
use h2::client::{self, SendRequest};
use tokio::sync::{Mutex as Lock, Notify, watch};
use tokio::time;

use crate::alive;
use crate::calls::coming;
use crate::status::{self, Status};

/// How many bytes of an answer may come before the program takes them.
const WINDOW: u32 = 1024 * 1024;

/// The same for all answers of a connection together: as much as the protocol allows. With less, some that the program
/// does not read yet would keep every other one from coming.
const TOGETHER: u32 = 0x7fff_ffff;

/// How many bytes in the smallest messages may be on their way through `h2`.
const SMALL: u32 = 4 * WINDOW;

/// How large the headers of an answer may be, and those at its end. A failure can say much in its details. What is larger
/// than this ends only its call, and what is four times as large the connection with all of its calls.
const HEADERS: u32 = 1024 * 1024;

/// How many connections to one server there are at most. Another one begins when the server lets the
/// others have no more calls.
const CONNECTIONS: usize = 8;

/// How long connecting to a server may take.
const CONNECTING: Duration = Duration::from_secs(20);

/// How often it is looked whether the server allows more calls than before, which wakes nobody.
const LOOK: Duration = Duration::from_secs(1);

/// The servers that were called, by what connections can be shared for.
static KEPT: Mutex<BTreeMap<String, Arc<Server>>> = Mutex::new(BTreeMap::new());

/// The connections to one server.
#[derive(Default)]
pub(super) struct Server {
    state: Mutex<State>,
    /// Where calls without a place wait. Only the first one looks for a place.
    line: Lock<()>,
    /// Told when a call gave its place back.
    freed: Arc<Notify>,
}

#[derive(Default)]
struct State {
    open: Vec<Connection>,
    /// The connection that is made now. Its sender is gone when that has ended.
    made: Option<watch::Receiver<()>>,
    /// How often none could be made, and why the last time.
    failures: usize,
    why: Status,
}

/// A connection that takes calls.
struct Connection {
    sender: SendRequest<Bytes>,
    together: Arc<Together>,
    /// When a call got it last.
    used: Moment,
}

/// The place of a call on a connection, until this is dropped.
pub(crate) struct Place {
    pub(crate) ride: Ride,
    /// After the ride, so that whoever hears of the place finds it.
    _freed: Freed,
}

struct Freed(Arc<Notify>);

impl Drop for Freed {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

impl Server {
    pub(super) fn of(address: &Address) -> Arc<Server> {
        let mut all = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(all.entry(address.origin()).or_default())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place for a call, as soon as there is one and nobody waits for longer.
    pub(super) async fn place(
        self: &Arc<Server>,
        address: &Arc<Address>,
    ) -> Result<(SendRequest<Bytes>, Place), Status> {
        let seen = {
            let mut state = self.state();
            let seen = state.failures;
            if let Ok(_line) = self.line.try_lock()
                && let Some(found) = Self::free_in(&mut state, &self.freed)
            {
                return Ok(found);
            }
            seen
        };
        let _first = self.line.lock().await;
        loop {
            if let Some(found) = self.free() {
                return Ok(found);
            }
            let made = {
                let mut state = self.state();
                if state.failures != seen {
                    return Err(state.why.clone());
                }
                self.made(&mut state, address)
            };
            // One that comes back before this line leaves a mark, with which it ends at once.
            let freed = self.freed.notified();
            match made {
                Some(mut made) => {
                    race::unless(freed, async { made.changed().await.unwrap_or_default() }).await;
                }
                None => drop(time::timeout(LOOK, freed).await),
            }
        }
    }

    /// A place on a connection that has one now.
    fn free(&self) -> Option<(SendRequest<Bytes>, Place)> {
        Self::free_in(&mut self.state(), &self.freed)
    }

    fn free_in(state: &mut State, freed: &Arc<Notify>) -> Option<(SendRequest<Bytes>, Place)> {
        state.open.retain_mut(|connection| !connection.is_over());
        state.open.iter_mut().find_map(|connection| {
            let most = connection.sender.current_max_send_streams();
            let ride = connection.together.place(most)?;
            connection.used = Moment::now();
            let place = Place {
                ride,
                _freed: Freed(Arc::clone(freed)),
            };
            Some((connection.sender.clone(), place))
        })
    }

    /// The connection that is made now, or a new one if there may be another one.
    fn made(
        self: &Arc<Server>,
        state: &mut State,
        address: &Arc<Address>,
    ) -> Option<watch::Receiver<()>> {
        if state.made.is_some() || state.open.len() >= CONNECTIONS {
            return state.made.clone();
        }
        let (sender, made) = watch::channel(());
        state.made = Some(made.clone());
        let (server, address) = (Arc::clone(self), Arc::clone(address));
        reactor::begin(async move {
            let connected = connect(&address).await;
            let mut state = server.state();
            match connected {
                Ok(connection) => state.open.push(connection),
                Err(why) => {
                    state.failures += 1;
                    state.why = why;
                }
            }
            state.made = None;
            drop(state);
            drop(sender);
        });
        Some(made)
    }
}

impl Connection {
    /// Whether it takes no more calls: it ended, nothing comes on it, or it had no call for so long that it should have
    /// been closed, which a machine that sleeps does not do. The calls that run on it go on.
    fn is_over(&mut self) -> bool {
        let mut context = Context::from_waker(Waker::noop());
        let is_closed = matches!(self.sender.poll_ready(&mut context), Poll::Ready(Err(_)));
        let is_forgotten = || !self.together.is_busy() && self.used.elapsed() > alive::UNUSED_TIME;
        is_closed || self.together.is_silent() || is_forgotten()
    }
}

/// Connects to a server, and waits until it begins to speak: one that only takes connections, as while it starts, would
/// get a new one from each call that gave up. The connection runs on the threads of the reactor.
async fn connect(address: &Address) -> Result<Connection, Status> {
    let made = time::timeout(CONNECTING, begun(address)).await;
    made.unwrap_or_else(|_| Err(unavailable("the server did not answer".to_owned())))
}

fn unavailable(why: String) -> Status {
    Status::new(status::UNAVAILABLE, why).never_begun()
}

async fn begun(address: &Address) -> Result<Connection, Status> {
    let of_another =
        |error: h2::Error| unavailable(format!("the server does not speak HTTP/2: {error}"));
    let together = Arc::new(Together::default());
    let stream = address.connect().await;
    let stream = stream.map_err(|problem| unavailable(problem.to_string()))?;
    // Without it, the connection works as well, but nobody notices for long that it is broken.
    drop(alive::watch(stream.tcp()));
    let made = client::Builder::new()
        .initial_window_size(WINDOW)
        .initial_connection_window_size(TOGETHER)
        .data_frame_budget(coming::budget(SMALL))
        .max_header_list_size(HEADERS)
        .enable_push(false)
        .handshake(Heard::new(stream, &together))
        .await;
    let (sender, mut connection) = made.map_err(of_another)?;
    let pings = connection.ping_pong();
    let of_connection = Arc::clone(&together);
    let running = reactor::begin_for(async move {
        let over = async {
            alive::over(pings, || of_connection.is_busy(), alive::OF_A_CLIENT).await;
        };
        race::unless(connection, over).await
    });
    let begins = together.begins();
    if let Some(ended) = race::unless(running, begins).await {
        let error = ended.ok().flatten().and_then(Result::err);
        let closed = || unavailable("the server closed the connection".to_owned());
        return Err(error.map_or_else(closed, of_another));
    }
    Ok(Connection {
        sender,
        together,
        used: Moment::now(),
    })
}
