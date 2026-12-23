//! Web servers: listening, taking requests in order, and stopping (PRG-18). Each connection runs
//! on the threads of the reactor with hyper, and keeps itself alive between requests.

use std::collections::BTreeMap;
use std::future::{self, Future};
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::addresses;
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::race::{self, Stopper};
use asterion_runtime_io::reactor::{self, Waited, Work};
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

use super::answers::{self, Waiting};
use super::arrived::{self, Arrival, Arrived, Peer};
use super::ending::finishing::{Finishing, Open};
use super::open_files;
use super::secure::{self, Keys};
use crate::io::Io;
use crate::io::upgraded::Running;
use crate::problems::{self, HttpProblem};
use crate::shapes::{self, Settings};
use crate::streams;
use crate::timer;

/// A server that listens.
struct Server {
    address: String,
    queue: Lock<mpsc::UnboundedReceiver<Arrived>>,
    stopped: Stopper,
    /// Its end when the program is asked to stop.
    finishing: Arc<Finishing>,
    /// The task of Tokio that takes connections and owns the socket that listens.
    taking: Mutex<Option<JoinHandle<Option<()>>>>,
}

/// How long a connection may wait for the head of a request, between requests and before the
/// first one: then it is closed, as on JavaScript. The same time holds between the requests of HTTP/2 (`idle.rs`).
pub(super) const WAITING_FOR_A_HEAD: Duration = Duration::from_secs(5);

/// How many connections a server has open at once, unless its settings say another number.
const MOST_CONNECTIONS: usize = 10_000;

/// How long the server waits before it takes connections again after the system refused one, as
/// when the program has as many files open as it may.
const AFTER_A_REFUSAL: Duration = Duration::from_millis(50);

/// The servers that listen, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Server>>> = Mutex::new(BTreeMap::new());

/// `HttpServer.listen(address)`.
#[must_use]
pub fn listen(address: u64) -> Pair {
    let settings = Settings {
        connections: MOST_CONNECTIONS,
        tls: None,
    };
    listen_settings(address, &settings)
}

/// `HttpSetup.listen(address, settings)`.
#[must_use]
pub fn listen_setup(address: u64, settings: u64) -> Pair {
    listen_settings(address, &shapes::settings(settings))
}

/// Listens at an address with these settings. Reads the keys, if there are any, before.
fn listen_settings(address: u64, settings: &Settings) -> Pair {
    let address = text::string(address);
    let keys = match settings.tls.as_ref().map(secure::keys).transpose() {
        Ok(keys) => keys.map(Arc::new),
        Err(problem) => {
            return results::answer(Waited::Done(()), |()| problem.failure_at(&address));
        }
    };
    let setup = Setup {
        connections: settings.connections,
        keys,
    };
    listen_with(&address, setup)
}

/// How a server listens.
struct Setup {
    connections: usize,
    /// The keys of a server that speaks TLS.
    keys: Option<Arc<Keys>>,
}

/// Listens at `address`.
fn listen_with(address: &str, setup: Setup) -> Pair {
    let Some(parsed) = addresses::parse(address) else {
        return results::answer(Waited::Done(()), |()| {
            HttpProblem::BadUrl.failure_at(address)
        });
    };
    let target = address.to_owned();
    let waited = reactor::wait(Work::Request, async move {
        let bound = TcpListener::bind((parsed.host.as_str(), parsed.port)).await;
        bound.map_err(|error| problems::of_listening(&error, &target))
    });
    results::answer(waited, |bound| match bound {
        Ok(listener) => results::ok_object(listening(listener, address, setup)),
        Err(problem) => problem.failure_at(address),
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
        finishing: Arc::new(Finishing::new()),
        taking: Mutex::new(None),
    });
    let arrival = Arc::new(Arrival { queue: sender });
    let stopped = server.stopped.stopped();
    let finished = server.finishing.asked();
    let taking = take(listener, setup, arrival, Arc::clone(&server));
    let taking = race::unless(taking, race::either(stopped, finished));
    let taking = reactor::tokio().spawn(taking);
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
        let finishing = Arc::clone(&server.finishing);
        let place = (place, server.finishing.opened());
        if let Some(keys) = &setup.keys {
            let connection = secure::serve(keys, stream, from, arrival, finishing);
            reactor::tokio().spawn(until_closed(connection, stopped, place));
        } else {
            let connection = serve(stream, from, arrival, finishing);
            reactor::tokio().spawn(until_closed(connection, stopped, place));
        }
    }
}

/// Runs a connection until it closes or the server stops, and then gives its place to another one.
async fn until_closed(
    connection: impl Future<Output = ()>,
    stopped: impl Future<Output = ()>,
    place: (OwnedSemaphorePermit, Open),
) {
    race::unless(connection, stopped).await;
    drop(place);
}

/// Answers the requests of one connection.
fn serve(
    stream: TcpStream,
    from: Arc<str>,
    arrival: Arc<Arrival>,
    finishing: Arc<Finishing>,
) -> impl Future<Output = ()> {
    drop(stream.set_nodelay(true));
    let peer = Peer {
        from,
        client: None,
        running: Running::default(),
    };
    serve_http1(stream, Arc::new(peer), arrival, finishing)
}

/// Answers the requests of one connection with HTTP/1.1, also over TLS, and runs what goes on in
/// another protocol on it afterwards. When the server ends, the connection closes after the request
/// that runs on it.
pub(crate) fn serve_http1<S>(
    stream: S,
    peer: Arc<Peer>,
    arrival: Arc<Arrival>,
    finishing: Arc<Finishing>,
) -> impl Future<Output = ()> + use<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let of_connection = Arc::clone(&peer);
    let service = service_fn(move |request| {
        arrived::arrived(request, Arc::clone(&peer), Arc::clone(&arrival))
    });
    let connection = http1::Builder::new()
        .timer(timer::Tokio)
        .header_read_timeout(WAITING_FOR_A_HEAD)
        .serve_connection(Io(stream), service)
        .with_upgrades();
    async move {
        let mut connection = pin!(connection);
        let ended = race::unless(connection.as_mut(), finishing.asked()).await;
        if ended.is_none() {
            connection.as_mut().graceful_shutdown();
            drop(connection.await);
        }
        of_connection.running.ended().await;
    }
}

/// `HttpServer.next(server)`: waits for the next request.
#[must_use]
pub fn next(server: u64) -> Pair {
    let Some(found) = server_of(server) else {
        return failure::raised(STOPPED);
    };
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
    let waited = reactor::wait(Work::Request, async move {
        let stopped = found.stopped.stopped();
        let taking = async {
            match found.queue.lock().await.recv().await {
                Some(arrived) => arrived,
                // The program ends, and its last connection closed. It is stopped while it waits.
                None => future::pending().await,
            }
        };
        race::unless(taking, stopped).await
    });
    results::answer(waited, |arrived| match arrived {
        Some(arrived) => results::ok_object(asked(arrived)),
        None => HttpProblem::NoAnswer(STOPPED.to_owned()).failure_at(&address),
    })
}

/// The `Asked` of a request that arrived, which then waits for its answer.
fn asked(arrived: Arrived) -> u64 {
    let number = handles::number(Handle::Asked);
    let gone = Arc::clone(&arrived.gone);
    streams::keep_request(number, &arrived.in_parts.url, arrived.in_parts.body, gone);
    let request = arrived.request.take();
    let asked = shapes::asked(number, request, &arrived.peer);
    let waiting = Waiting::new(arrived.answer, arrived.gone, arrived.peer, arrived.upgrade);
    answers::waits(number, waiting);
    asked
}

/// The ends of the servers that listen.
pub(super) fn finishing() -> Vec<Arc<Finishing>> {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.values()
        .map(|server| Arc::clone(&server.finishing))
        .collect()
}

/// The message of the panic for the use of a server that was stopped.
const STOPPED: &str = "the server was stopped";

/// The server of a `Server`, or `None` for one that was stopped.
fn server_of(server: u64) -> Option<Arc<Server>> {
    let number = objects::field(server, 0);
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.get(&number).map(Arc::clone)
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
#[must_use]
pub fn stop(server: u64) -> Pair {
    let number = objects::field(server, 0);
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    let Some(found) = removed else {
        return failure::raised(STOPPED);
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
        drop(reactor::wait(Work::Request, taking));
    }
    results::unit()
}
