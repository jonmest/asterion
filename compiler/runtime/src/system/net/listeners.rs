//! Listeners: listening, taking connections, and stopping.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use tokio::net::TcpListener;

use super::connections;
use super::problems::{self, NetProblem};
use crate::system::addresses;
use crate::system::race::{self, Stopper};
use crate::system::reactor::{self, Waited};
use crate::system::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{text, values};

/// A listener that takes connections.
struct Listener {
    address: String,
    taking: TcpListener,
    stopped: Stopper,
}

/// The listeners that listen, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Listener>>> = Mutex::new(BTreeMap::new());

/// The last number that a listener got.
static LAST: AtomicU64 = AtomicU64::new(0);

/// `Net.listen(address)`.
pub(crate) fn listen(address: u64) -> Pair {
    let address = text::string(address);
    let Some(parsed) = addresses::parse(&address) else {
        return results::answer(Waited::Done(()), |()| {
            NetProblem::BadAddress.failure(&address)
        });
    };
    let target = address.clone();
    let waited = reactor::wait(async move {
        let bound = TcpListener::bind((parsed.host.as_str(), parsed.port)).await;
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
    let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
    let kept = Listener {
        address: address.clone(),
        taking: listener,
        stopped: Stopper::new(),
    };
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, Arc::new(kept));
    values::fields(0, &[number, text::new(&address)], 0b10)
}

/// `Net.accept(listener)`: waits for the next connection.
pub(crate) fn accept(listener: u64) -> Pair {
    let number = objects::field(listener, 0);
    let found = {
        let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        open.get(&number).map(Arc::clone)
    };
    let Some(found) = found else {
        failure::panic("the listener was stopped")
    };
    let address = found.address.clone();
    let waited = reactor::wait(async move {
        let stopped = found.stopped.stopped();
        let accepted = race::unless(found.taking.accept(), stopped).await;
        match accepted {
            Some(Ok((stream, _))) => Ok(stream),
            Some(Err(error)) => Err(problems::of(&error, "accept", &found.address)),
            None => Err(NetProblem::Closed),
        }
    });
    results::answer(waited, |accepted| match accepted {
        Ok(stream) => results::ok_object(connections::opened(stream)),
        Err(problem) => problem.failure(&address),
    })
}

/// `Net.stop(listener)`. Stopping a listener that was stopped is a panic.
pub(crate) fn stop(listener: u64) {
    let number = objects::field(listener, 0);
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    match removed {
        Some(found) => found.stopped.stop(),
        None => failure::panic("the listener was stopped"),
    }
}
