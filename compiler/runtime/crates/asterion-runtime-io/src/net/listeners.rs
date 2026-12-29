//! Listeners: listening, taking connections, and stopping.

use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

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
use crate::handles::{self, Handle};
use crate::race::{self, Stopper};
use crate::reactor::{self, Waited, Work};
use crate::results;
use crate::servers::full::Full;
use crate::servers::places::AFTER_A_REFUSAL;

/// A listener that takes connections.
struct Listener {
    address: String,
    taking: TcpListener,
    stopped: Stopper,
    /// What was said about connections that the system did not give.
    full: Mutex<Full>,
}

impl Listener {
    /// Says it if the program can have no more connections.
    fn refused(&self, error: &io::Error) {
        let mut full = self.full.lock().unwrap_or_else(PoisonError::into_inner);
        let _is_full = full.refused(&self.address, error);
    }
}

/// The listeners that listen, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Listener>>> = Mutex::new(BTreeMap::new());

/// `Tcp.listen(address)`.
#[must_use]
pub fn listen(address: u64) -> Pair {
    let address = text::string(address);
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
        Ok(listener) => results::ok_object(listening(listener, &address)),
        Err(problem) => problem.failure(&address),
    })
}

/// Keeps a listener, and gives back its `Listener`.
fn listening(listener: TcpListener, address: &str) -> u64 {
    let address = listener
        .local_addr()
        .map_or_else(|_| address.to_owned(), addresses::text);
    let number = handles::number(Handle::Listener);
    let kept = Listener {
        address: address.clone(),
        taking: listener,
        stopped: Stopper::new(),
        full: Mutex::default(),
    };
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, Arc::new(kept));
    let held = handles::held(Handle::Listener, number);
    values::fields(0, &[number, text::new(&address), held], 0b110)
}

/// The message of the panic for the use of a listener that was stopped.
const STOPPED: &str = "the listener was stopped";

/// `Tcp.accept(listener)`: waits for the next connection.
pub fn accept(listener: u64) -> Pair {
    let number = objects::field(listener, 0);
    let found = {
        let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        open.get(&number).map(Arc::clone)
    };
    let Some(found) = found else {
        return failure::raised(STOPPED);
    };
    let address = found.address.clone();
    let waited = reactor::wait(Work::Connection, async move {
        let stopped = found.stopped.stopped();
        let accepted = race::unless(taken(&found), stopped).await;
        accepted.ok_or(NetProblem::Closed)
    });
    results::answer(waited, |accepted| match accepted {
        Ok(stream) => results::ok_object(connections::opened(stream)),
        Err(problem) => problem.failure(&address),
    })
}

/// The next connection. The system gives none for a client that left again, and while the program has as many
/// files open as it may. Neither is the end of a server: it takes the next one, or waits until there is room.
async fn taken(listener: &Listener) -> TcpStream {
    loop {
        match listener.taking.accept().await {
            Ok((stream, _)) => return stream,
            Err(error) => listener.refused(&error),
        }
        time::sleep(AFTER_A_REFUSAL).await;
    }
}

/// `Tcp.stop(listener)`. Stopping a listener that was stopped is a panic.
#[must_use]
pub fn stop(listener: u64) -> Pair {
    if remove(objects::field(listener, 0)) {
        results::unit()
    } else {
        failure::raised(STOPPED)
    }
}

/// Stops the listener with a number if it listens, when the last reference to its `Listener` went.
pub fn unused(number: u64) {
    remove(number);
}

/// Stops the listener with a number, and says whether it listened.
fn remove(number: u64) -> bool {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    removed.is_some_and(|found| {
        found.stopped.stop();
        true
    })
}
