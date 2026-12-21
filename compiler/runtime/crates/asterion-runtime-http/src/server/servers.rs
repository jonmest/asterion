//! Web servers: listening, taking requests in order, and stopping (PRG-18). Each connection runs
//! on the threads of the reactor with hyper, and keeps itself alive between requests.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::addresses;
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::race::{self, Stopper};
use asterion_runtime_io::reactor::{self, Waited};
use asterion_runtime_io::results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::text;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex as Lock;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::task::JoinHandle;
use tokio::time;

use super::answers;
use super::arrived::{self, Arrival, Arrived, Bodies, Peer};
use super::open_files;
use super::secure::{self, Keys};
use crate::io::Io;
use crate::problems::{self, HttpProblem};
use crate::shapes::{self, Settings, Tls};
use crate::streams::{self, Source};
use crate::timer;

/// A server that listens.
struct Server {
    address: String,
    queue: Lock<mpsc::UnboundedReceiver<Arrived>>,
    stopped: Stopper,
    /// The task of Tokio that takes connections and owns the socket that listens.
    taking: Mutex<Option<JoinHandle<Option<()>>>>,
}

/// How long a connection may wait for the head of a request, between requests and before the
/// first one: then it is closed. Node, under the JavaScript target, closes a connection that waits
/// between requests after 5 seconds as well, but waits 60 seconds for the first head and for one
/// that has begun. The same time holds between the requests of HTTP/2 (`idle.rs`).
pub(super) const WAITING_FOR_A_HEAD: Duration = Duration::from_secs(5);

/// How many connections a server has open at once, unless its settings say another number.
const MOST_CONNECTIONS: usize = 10_000;

/// How long the server waits before it takes connections again after the system refused one, as
/// when the program has as many files open as it may.
const AFTER_A_REFUSAL: Duration = Duration::from_millis(50);

/// The servers that listen, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Server>>> = Mutex::new(BTreeMap::new());

/// `HttpServer.listen(address)`, or `HttpParts.listen(address)` for bodies in parts.
#[must_use]
pub fn listen(address: u64, bodies: Bodies) -> Pair {
    listen_settings(address, &settings(bodies, None))
}

/// `HttpsServer.listen(address, keys)`, or `HttpsServer.listen_in_parts(address, keys)`.
#[must_use]
pub fn listen_tls(address: u64, keys: u64, bodies: Bodies) -> Pair {
    listen_settings(
        address,
        &settings(bodies, Some(shapes::tls_without_clients(keys))),
    )
}

/// `HttpSetup.listen(address, settings)`.
#[must_use]
pub fn listen_setup(address: u64, settings: u64) -> Pair {
    listen_settings(address, &shapes::settings(settings))
}

/// The settings of a server that the program gave none.
fn settings(bodies: Bodies, tls: Option<Tls>) -> Settings {
    Settings {
        connections: MOST_CONNECTIONS,
        bodies,
        tls,
    }
}

/// Listens at an address with these settings. Reads the keys, if there are any, before.
fn listen_settings(address: u64, settings: &Settings) -> Pair {
    let address = text::string(address);
    let keys = match settings.tls.as_ref().map(secure::keys).transpose() {
        Ok(keys) => keys.map(Arc::new),
        Err(problem) => {
            return results::answer(Waited::Done(()), |()| problem.failure(&address));
        }
    };
    let setup = Setup {
        connections: settings.connections,
        bodies: settings.bodies,
        keys,
    };
    listen_with(&address, setup)
}

/// How a server listens.
struct Setup {
    connections: usize,
    bodies: Bodies,
    /// The keys of a server that speaks TLS.
    keys: Option<Arc<Keys>>,
}

/// Listens at `address`.
fn listen_with(address: &str, setup: Setup) -> Pair {
    let Some(parsed) = addresses::parse(address) else {
        return results::answer(Waited::Done(()), |()| HttpProblem::BadUrl.failure(address));
    };
    let target = address.to_owned();
    let waited = reactor::wait(async move {
        let bound = TcpListener::bind((parsed.host.as_str(), parsed.port)).await;
        bound.map_err(|error| problems::of_listening(&error, &target))
    });
    results::answer(waited, |bound| match bound {
        Ok(listener) => results::ok_object(listening(listener, address, setup)),
        Err(problem) => problem.failure(address),
    })
}

/// Keeps a server that listens, starts to take its connections, and gives back its `Server`.
fn listening(listener: TcpListener, address: &str, setup: Setup) -> u64 {
    open_files::allow_more();
    let address = listener
        .local_addr()
        .map_or_else(|_| address.to_owned(), addresses::text);
    let (sender, queue) = mpsc::unbounded_channel();
    let server = Arc::new(Server {
        address: address.clone(),
        queue: Lock::new(queue),
        stopped: Stopper::new(),
        taking: Mutex::new(None),
    });
    let arrival = Arc::new(Arrival {
        bodies: setup.bodies,
        queue: sender,
    });
    let stopped = server.stopped.stopped();
    let taking = reactor::tokio().spawn(race::unless(
        take(listener, setup, arrival, Arc::clone(&server)),
        stopped,
    ));
    *server.taking.lock().unwrap_or_else(PoisonError::into_inner) = Some(taking);
    let number = handles::number(Handle::Server);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, server);
    shapes::server(number, &address)
}

/// Takes the connections of a listener, each into a task of Tokio, until the server stops. While
/// as many are open as may be, it takes no more: they wait in the system until one closes.
async fn take(listener: TcpListener, setup: Setup, arrival: Arc<Arrival>, server: Arc<Server>) {
    let most = setup.connections.clamp(1, Semaphore::MAX_PERMITS);
    let places = Arc::new(Semaphore::new(most));
    loop {
        let Ok(place) = Arc::clone(&places).acquire_owned().await else {
            return;
        };
        let Ok((stream, peer)) = listener.accept().await else {
            time::sleep(AFTER_A_REFUSAL).await;
            continue;
        };
        let from: Arc<str> = Arc::from(addresses::text(peer));
        let arrival = Arc::clone(&arrival);
        let stopped = server.stopped.stopped();
        if let Some(keys) = &setup.keys {
            let connection = secure::serve(keys, stream, from, arrival);
            reactor::tokio().spawn(until_closed(connection, stopped, place));
        } else {
            let connection = serve(stream, from, arrival);
            reactor::tokio().spawn(until_closed(connection, stopped, place));
        }
    }
}

/// Runs a connection until it closes or the server stops, and then gives its place to another one.
async fn until_closed(
    connection: impl Future<Output = ()>,
    stopped: impl Future<Output = ()>,
    place: OwnedSemaphorePermit,
) {
    race::unless(connection, stopped).await;
    drop(place);
}

/// Answers the requests of one connection.
fn serve(stream: TcpStream, from: Arc<str>, arrival: Arc<Arrival>) -> impl Future<Output = ()> {
    drop(stream.set_nodelay(true));
    let peer = Peer { from, client: None };
    serve_http1(stream, Arc::new(peer), arrival)
}

/// Answers the requests of one connection with HTTP/1.1, also over TLS.
pub(crate) fn serve_http1<S>(
    stream: S,
    peer: Arc<Peer>,
    arrival: Arc<Arrival>,
) -> impl Future<Output = ()> + use<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let service = service_fn(move |request| {
        arrived::arrived(request, Arc::clone(&peer), Arc::clone(&arrival))
    });
    let connection = http1::Builder::new()
        .timer(timer::Tokio)
        .header_read_timeout(WAITING_FOR_A_HEAD)
        .serve_connection(Io(stream), service);
    async move {
        drop(connection.await);
    }
}

/// `HttpServer.next(server)`: waits for the next request.
#[must_use]
pub fn next(server: u64) -> Pair {
    let found = server_of(server);
    // Under load a request has often arrived already, and then nothing waits.
    let arrived = found
        .queue
        .try_lock()
        .ok()
        .and_then(|mut queue| queue.try_recv().ok());
    if let Some(arrived) = arrived {
        return results::answer(Waited::Done(()), |()| results::ok_object(asked(arrived)));
    }
    let address = found.address.clone();
    let waited = reactor::wait(async move {
        let stopped = found.stopped.stopped();
        let taking = async { found.queue.lock().await.recv().await };
        race::unless(taking, stopped).await.flatten()
    });
    results::answer(waited, |arrived| match arrived {
        Some(arrived) => results::ok_object(asked(arrived)),
        None => HttpProblem::NoAnswer("the server was stopped".to_owned()).failure(&address),
    })
}

/// The `Asked` of a request that arrived, which then waits for its answer.
fn asked(arrived: Arrived) -> u64 {
    let number = handles::number(Handle::Asked);
    if let Some(in_parts) = arrived.in_parts {
        streams::keep(number, &in_parts.url, in_parts.body, Source::Request);
    }
    let request = arrived.request.take();
    let asked = shapes::asked(number, request, &arrived.peer);
    answers::waits(number, arrived.answer, arrived.gone, arrived.peer);
    asked
}

/// The server of a `Server`. Panics for one that was stopped.
fn server_of(server: u64) -> Arc<Server> {
    let number = objects::field(server, 0);
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    match open.get(&number) {
        Some(found) => Arc::clone(found),
        None => failure::panic("the server was stopped"),
    }
}

/// Stops the server `number` if it listens, when the last reference to its `Server` went.
pub(crate) fn unused(number: u64) {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    if let Some(found) = removed {
        found.stopped.stop();
    }
}

/// `HttpServer.stop(server)`: stops listening and ends its connections. Stopping a server that
/// was stopped is a panic.
pub fn stop(server: u64) {
    let number = objects::field(server, 0);
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    let Some(found) = removed else {
        failure::panic("the server was stopped")
    };
    found.stopped.stop();
    // The address is free again when `stop` gives back, as on JavaScript: the task that owns the
    // socket may run on another thread.
    let taking = found
        .taking
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(taking) = taking {
        drop(reactor::wait(taking));
    }
}
