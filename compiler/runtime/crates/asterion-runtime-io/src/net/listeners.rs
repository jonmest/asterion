//! Listeners: listening, taking connections, and stopping.

use std::net::SocketAddr;
use std::sync::Arc;

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{text, values};
use tokio::net::{TcpListener, TcpStream};
use tokio::time;

use super::connections;
use super::names;
use super::problems::{self, NetProblem};
use crate::addresses;
use crate::handles::{self, Handle, HasHandle, Opened};
use crate::race::{self, Stopper};
use crate::reactor::{self, Waited, Work};
use crate::results;
use crate::servers::notices::{self, Notices};
use crate::servers::places::{self, AFTER_A_REFUSAL};

/// A listener that takes connections.
struct Listener {
    address: String,
    taking: TcpListener,
    stopped: Stopper,
    /// Where it says that the program can have no more connections.
    notices: Arc<Notices>,
}

impl HasHandle for Listener {
    const HANDLE: Handle = Handle::Listener;
    const FIELD: u32 = 2;
}

/// `Tcp.listen(address, notices)`.
#[must_use]
pub fn listen(address: u64, notices: u64) -> Pair {
    let address = text::string(address);
    let notices = if values::tag(notices) == 0 {
        notices::of(objects::field(notices, 0))
    } else {
        Arc::default()
    };
    let Some(parsed) = addresses::parse(&address) else {
        return results::answer(Waited::Done(()), |()| {
            NetProblem::BadAddress.failure(&address)
        });
    };
    let target = address.clone();
    let waited = reactor::wait(Work::Connection, async move {
        let found = names::look_up(&parsed.host, parsed.port).await;
        let bound = TcpListener::bind(&*found.map_err(problems::of_name)?).await;
        bound.map_err(|error| problems::of(&error, "listen", &target))
    });
    results::answer(waited, |bound| match bound {
        Ok(listener) => results::ok_object(listening(listener, &address, notices)),
        Err(problem) => problem.failure(&address),
    })
}

/// Keeps a listener, and gives back its `Listener`.
fn listening(listener: TcpListener, address: &str, notices: Arc<Notices>) -> u64 {
    let address = listener
        .local_addr()
        .map_or_else(|_| address.to_owned(), addresses::text);
    let kept = Listener {
        address: address.clone(),
        taking: listener,
        stopped: Stopper::new(),
        notices,
    };
    let Opened { number, held } = handles::opened(Arc::new(kept));
    values::fields(0, &[number, text::new(&address), held], 0b110)
}

/// The message of the panic for the use of a listener that was stopped.
const STOPPED: &str = "the listener was stopped";

/// `Tcp.accept(listener)`: waits for the next connection.
#[must_use]
pub fn accept(listener: u64) -> Pair {
    let Some(found) = handles::find::<Listener>(listener) else {
        return failure::raised(STOPPED);
    };
    let waited = reactor::wait(Work::Connection, async move {
        let stopped = found.stopped.stopped();
        let accepted = race::unless(taken(&found), stopped).await;
        accepted.ok_or(NetProblem::Closed)
    });
    results::answer(waited, |accepted| match accepted {
        Ok((stream, peer)) => results::ok_object(connections::opened(stream, peer)),
        Err(problem) => problem.failure(text::as_str(objects::field(listener, 1))),
    })
}

/// The next connection. The system gives none for a client that left again, and while the program has as many
/// files open as it may. Neither is the end of a server: it takes the next one, or waits until there is room.
async fn taken(listener: &Listener) -> (TcpStream, SocketAddr) {
    loop {
        match listener.taking.accept().await {
            Ok((stream, peer)) => return (stream, peer),
            Err(error) => {
                places::is_refused(&listener.notices, &listener.address, &error);
            }
        }
        time::sleep(AFTER_A_REFUSAL).await;
    }
}

/// `Tcp.stop(listener)`. Stopping a listener that was stopped is a panic.
#[must_use]
pub fn stop(listener: u64) -> Pair {
    if ends(handles::close(listener)) {
        results::unit()
    } else {
        failure::raised(STOPPED)
    }
}

/// Stops the listener of a `Held` if it listens, when the last reference to that went.
pub fn unused(held: u64) {
    ends(handles::take_back(held));
}

/// Stops a listener, and says whether there was one.
fn ends(listener: Option<Arc<Listener>>) -> bool {
    listener.is_some_and(|found| {
        found.stopped.stop();
        true
    })
}
