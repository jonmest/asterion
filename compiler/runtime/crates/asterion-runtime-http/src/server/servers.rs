//! Web servers: listening, taking requests in order, and stopping (PRG-18). Each connection runs
//! on the threads of the reactor with hyper, and keeps itself alive between requests.

use std::collections::BTreeMap;
use std::future::{self, Future};
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::addresses;
use asterion_runtime_io::ending;
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::places::{Place, Places, Seat};
use asterion_runtime_io::race::{self, Stopper};
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_io::told;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::text;
use hyper::StatusCode;
use hyper::header::{CONNECTION, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex as Lock;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time;

use super::answers::{self, Waiting};
use super::arrived::{self, Arrival, Arrived, Peer};
use super::ending::finishing::{Finishing, Open};
use super::limits::busy;
use super::limits::patience::Patient;
use super::limits::unread::Unread;
use super::open_files;
use super::secure::{self, Keys};
use crate::io::Io;
use crate::io::upgraded::Running;
use crate::outgoing::Broken;
use crate::problems::{self, HttpProblem};
use crate::shapes::{self, Came, Settings};
use crate::streams::{self, OfRequest};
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

/// The most bytes of the head of a request of HTTP/1.1, with its first line. A longer one gets 431, or 414 if it is
/// the URL.
pub(super) const MOST_OF_HEAD: usize = 64 * 1024;

/// The same for the headers of a request of HTTP/2.
#[cfg(feature = "tls")]
pub(super) const MOST_OF_HEAD_HTTP2: u32 = 64 * 1024;

/// How many headers a request may have. One with more gets 431.
const MOST_HEADERS: usize = 100;

/// How long the server waits before it takes connections again after the system refused one, as
/// when the program has as many files open as it may.
const AFTER_A_REFUSAL: Duration = Duration::from_millis(50);

/// The servers that listen, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Server>>> = Mutex::new(BTreeMap::new());

/// `HttpServer.listen_at(address, settings)`. Reads the keys, if there are any, before.
#[must_use]
pub fn listen(address: u64, settings: u64) -> Pair {
    let address = text::string(address);
    let settings = shapes::settings(settings);
    let keys = match settings.tls.as_ref().map(secure::keys).transpose() {
        Ok(keys) => keys.map(Arc::new),
        Err(problem) => {
            return results::answer(Waited::Done(()), |()| problem.failure_at(&address));
        }
    };
    let Some(parsed) = addresses::parse(&address) else {
        return results::answer(Waited::Done(()), |()| {
            HttpProblem::BadUrl.failure_at(&address)
        });
    };
    let waited = reactor::wait(Work::Request, async move {
        let bound = TcpListener::bind((parsed.host.as_str(), parsed.port)).await;
        bound.map_err(|error| problems::of_listening(&error))
    });
    let setup = Setup { settings, keys };
    results::answer(waited, |bound| match bound {
        Ok(listener) => results::ok_object(listening(listener, &address, setup)),
        Err(problem) => problem.failure_at(&address),
    })
}

/// How a server listens.
struct Setup {
    settings: Settings,
    /// The keys of a server that speaks TLS.
    keys: Option<Arc<Keys>>,
}

/// Keeps a server that listens, starts to take its connections, and gives back what the program has of it.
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
        finishing: Arc::new(Finishing::new(
            setup.settings.idle,
            setup.settings.ends_within,
        )),
        taking: Mutex::new(None),
    });
    let arrival = Arc::new(Arrival { queue: sender });
    let stopped = server.stopped.stopped();
    let taking = Taking {
        setup,
        arrival,
        server: Arc::clone(&server),
    };
    let taking = race::unless(taking.run(listener), stopped);
    let taking = reactor::tokio().spawn(taking);
    *server.taking.lock().unwrap_or_else(PoisonError::into_inner) = Some(taking);
    told::ready();
    let number = handles::number(Handle::Server);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, server);
    shapes::server(number, &address)
}

/// What a connection has of its server: its place, and the end of the server.
pub(crate) struct Around {
    pub(crate) seat: Arc<Seat>,
    pub(crate) finishing: Arc<Finishing>,
}

/// What takes the connections of a server.
struct Taking {
    setup: Setup,
    arrival: Arc<Arrival>,
    server: Arc<Server>,
}

impl Taking {
    /// Takes the connections of a listener, each into a task of Tokio, until the server stops. While
    /// as many are open as may be, it takes no more: they wait in the system until one closes. When the program ends,
    /// those that wait there are the last ones.
    async fn run(self, listener: TcpListener) {
        let mut places = Places::new(self.setup.settings.most, &self.server.address);
        let finishing = &self.server.finishing;
        let coming = async {
            while let Some(free) = places.next(&listener).await {
                match listener.accept().await {
                    Ok((stream, peer)) => {
                        let place = (places.taken(free), finishing.opened());
                        self.begin(stream, peer, place);
                    }
                    Err(error) => {
                        places.refused(&error);
                        time::sleep(AFTER_A_REFUSAL).await;
                    }
                }
            }
        };
        race::unless(coming, finishing.end().leaves()).await;
        let last = ending::last_connections(listener).into_iter();
        let last: Vec<_> = last.map(|one| (one, finishing.opened())).collect();
        finishing.end().has_left();
        for (one, open) in last {
            let Some(free) = places.last().await else {
                return;
            };
            self.begin(one.stream, one.peer, (places.taken(free), open));
        }
    }

    /// Answers the requests of a connection in a task of Tokio.
    fn begin(&self, stream: TcpStream, peer: SocketAddr, place: (Place, Open)) {
        let from: Arc<str> = Arc::from(addresses::text(peer));
        let arrival = Arc::clone(&self.arrival);
        let stopped = self.server.stopped.stopped();
        let around = Around {
            seat: place.0.seat(),
            finishing: Arc::clone(&self.server.finishing),
        };
        if let Some(keys) = &self.setup.keys {
            let connection = secure::serve(keys, stream, from, arrival, around);
            reactor::tokio().spawn(until_closed(connection, stopped, place));
        } else {
            let connection = serve(stream, from, arrival, around);
            reactor::tokio().spawn(until_closed(connection, stopped, place));
        }
    }
}

/// Runs a connection until it closes or the server stops, and then gives its place to another one.
async fn until_closed(
    connection: impl Future<Output = ()>,
    stopped: impl Future<Output = ()>,
    place: (Place, Open),
) {
    race::unless(connection, stopped).await;
    drop(place);
}

/// Answers the requests of one connection.
fn serve(
    stream: TcpStream,
    from: Arc<str>,
    arrival: Arc<Arrival>,
    around: Around,
) -> impl Future<Output = ()> {
    drop(stream.set_nodelay(true));
    let peer = Peer {
        from,
        client: None,
        running: Running::default(),
        unread: Unread::default(),
    };
    serve_http1(stream, Arc::new(peer), arrival, around)
}

/// Answers the requests of one connection with HTTP/1.1, also over TLS, and runs what goes on in
/// another protocol on it afterwards. When the server ends, or somebody waits for a place, the connection
/// closes after the request that runs on it, and one that is new after its first request.
pub(crate) fn serve_http1<S>(
    stream: S,
    peer: Arc<Peer>,
    arrival: Arc<Arrival>,
    around: Around,
) -> impl Future<Output = ()> + use<S>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let of_connection = Arc::clone(&peer);
    let unread = peer.unread.clone();
    let Around { seat, finishing } = around;
    let of_service = Arc::clone(&seat);
    let of_reading = Arc::clone(&seat);
    let of_answers = Arc::clone(&finishing);
    let service = service_fn(move |request| {
        let answer = arrived::arrived(request, Arc::clone(&peer), Arc::clone(&arrival));
        let answer = busy::counted(&of_service, answer);
        let finishing = Arc::clone(&of_answers);
        let seat = Arc::clone(&of_service);
        async move {
            let mut answer = answer.await?;
            // So the client begins no other request on this connection.
            let closes = finishing.end().is_asked() || seat.is_crowded();
            if closes && answer.status() != StatusCode::SWITCHING_PROTOCOLS {
                let close = HeaderValue::from_static("close");
                answer.headers_mut().insert(CONNECTION, close);
            }
            Ok::<_, Broken>(answer)
        }
    });
    let connection = http1::Builder::new()
        .timer(timer::Tokio)
        // From the end of the answer before, so it is the time without a request as well.
        .header_read_timeout(finishing.idle())
        .max_buf_size(MOST_OF_HEAD)
        .max_headers(MOST_HEADERS)
        .serve_connection(Io(Patient::new(stream, Some(of_reading), unread)), service)
        .with_upgrades();
    async move {
        let mut connection = pin!(connection);
        let asked = finishing
            .end()
            .asked_on(|| (!seat.is_busy()).then(|| seat.idle()));
        let over = race::either(asked, seat.leaves());
        let ended = race::unless(connection.as_mut(), over).await;
        if ended.is_none() {
            // hyper would wait for the first request, which others who wait should not do.
            if !finishing.end().is_asked() && seat.is_silent() {
                return;
            }
            connection.as_mut().graceful_shutdown();
            drop(connection.await);
        }
        of_connection.running.ended().await;
    }
}

/// `HttpServer.next_request(server)`: waits for the next request.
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
        return results::answer(Waited::Done(()), |()| {
            results::ok_object(request_of(arrived))
        });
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
        Some(arrived) => results::ok_object(request_of(arrived)),
        None => HttpProblem::Other(STOPPED.to_owned()).failure_at(&address),
    })
}

/// The `Request` of a request that arrived, which then waits for its answer.
fn request_of(arrived: Arrived) -> u64 {
    let number = handles::number(Handle::Asked);
    let gone = Arc::clone(&arrived.gone);
    let came = Came {
        method: arrived.request.method,
        url: &arrived.in_parts.url,
        headers: arrived.request.take(),
    };
    let request = shapes::arrived_request(number, &came, &arrived.peer);
    let of_request = OfRequest {
        gone,
        unread: arrived.peer.unread.clone(),
    };
    streams::keep_request(
        number,
        &arrived.in_parts.url,
        arrived.in_parts.body,
        of_request,
    );
    let waiting = Waiting::new(arrived.answer, arrived.gone, arrived.peer, arrived.upgrade);
    answers::waits(number, waiting);
    request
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

/// The server of an `HttpOpen`, or `None` for one that was stopped.
fn server_of(server: u64) -> Option<Arc<Server>> {
    let number = objects::field(server, 0);
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.get(&number).map(Arc::clone)
}

/// Stops the server `number` if it listens, when the last reference to it went.
pub(crate) fn unused(number: u64) {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    if let Some(found) = removed {
        found.stopped.stop();
    }
}

/// `HttpServer.stop_server(server)`: stops listening and ends its connections. Stopping a server that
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
