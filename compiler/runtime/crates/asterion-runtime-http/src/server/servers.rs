//! Web servers: listening, taking requests in order, and stopping (PRG-18). Each connection runs
//! on the threads of the reactor with hyper, and keeps itself alive between requests.

use std::future::{self, Future};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_io::addresses;
use asterion_runtime_io::ending;
use asterion_runtime_io::handles::{self, Handle, HasHandle};
use asterion_runtime_io::names;
use asterion_runtime_io::places::{AFTER_A_REFUSAL, Place, Places, Seat};
use asterion_runtime_io::race::{self, Stopper};
use asterion_runtime_io::reactor::Begun;
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_io::told;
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
use tokio::time;

use super::answers::{Asked, Waiting};
use super::arrived::{self, Arrival, Arrived, Peer};
use super::ending::finishing::{Finishing, Open};
use super::limits::busy;
use super::limits::patience::Patient;
use super::open_files;
use super::secure::{self, Keys};
use crate::io::Io;
use crate::outgoing::Broken;
use crate::problems::{self, HttpProblem};
use crate::shapes::{self, Settings};
use crate::streams::{OfRequest, RequestBody};
use crate::timer;

/// A server that listens.
struct Server {
    address: String,
    queue: Lock<mpsc::UnboundedReceiver<Arrived>>,
    stopped: Stopper,
    /// Its end when the program is asked to stop.
    finishing: Arc<Finishing>,
    /// The task of Tokio that takes connections and owns the socket that listens.
    taking: Mutex<Option<Begun<Option<()>>>>,
}

/// The most bytes of the head of a request of HTTP/1.1, with its first line. A longer one gets 431, or 414 if it is
/// the URL.
pub(super) const MOST_OF_HEAD: usize = 64 * 1024;

/// The same for the headers of a request of HTTP/2.
#[cfg(feature = "tls")]
pub(super) const MOST_OF_HEAD_HTTP2: u32 = 64 * 1024;

/// How many headers a request may have. One with more gets 431.
const MOST_HEADERS: usize = 100;

impl HasHandle for Server {
    const HANDLE: Handle = Handle::Server;
    const FIELD: u32 = 4;
}

/// The ends of the servers that listen, for when the program ends.
static LISTENING: Mutex<Vec<Arc<Finishing>>> = Mutex::new(Vec::new());

fn all() -> MutexGuard<'static, Vec<Arc<Finishing>>> {
    LISTENING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `HttpServer.listen_at(address, settings)`. Reads the keys, if there are any, before.
#[must_use]
pub fn listen(address: u64, settings: u64) -> Pair {
    let address = text::string(address);
    let settings = shapes::settings(settings);
    let keys = settings.tls.as_ref();
    let keys = keys.map(|tls| secure::keys(tls, &settings.notices));
    let keys = match keys.transpose() {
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
        let found = names::look_up(&parsed.host, parsed.port)
            .await
            .map_err(|_| HttpProblem::BadUrl)?;
        let bound = TcpListener::bind(found.as_slice()).await;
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
        finishing: Arc::new(Finishing::new(&address, &setup.settings)),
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
    let taking = reactor::begin_for(taking);
    *server.taking.lock().unwrap_or_else(PoisonError::into_inner) = Some(taking);
    told::ready();
    all().push(Arc::clone(&server.finishing));
    shapes::server(handles::opened(server), &address)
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
        let Settings { most, notices, .. } = &self.setup.settings;
        let mut places = Places::new(*most, &self.server.address, notices);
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
        let from: Arc<str> = addresses::text_arc(peer);
        let arrival = Arc::clone(&self.arrival);
        let stopped = self.server.stopped.stopped();
        let around = Around {
            seat: place.0.seat(),
            finishing: Arc::clone(&self.server.finishing),
        };
        if let Some(keys) = &self.setup.keys {
            let connection = secure::serve(keys, stream, from, arrival, around);
            reactor::begin(until_closed(connection, stopped, place));
        } else {
            let connection = serve(stream, from, arrival, around);
            reactor::begin(until_closed(connection, stopped, place));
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
    let peer = Peer::new(from, None);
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
        let answer = arrived::arrived(request, Arc::clone(&peer), &arrival);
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
    // In a place of its own: what waits for it would hold it twice, as it got it and as it runs it.
    let mut connection = Box::pin(connection);
    async move {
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
    let Some(found) = handles::find::<Server>(server) else {
        return failure::raised(STOPPED);
    };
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
    let stopped = || {
        let problem = HttpProblem::Other(STOPPED.to_owned());
        problem.failure_at(text::as_str(shapes::address_of(server)))
    };
    results::answer(waited, |arrived| {
        arrived.map_or_else(stopped, |arrived| results::ok_object(request_of(arrived)))
    })
}

/// The `Request` of a request that arrived, which then waits for its answer.
fn request_of(arrived: Arrived) -> u64 {
    let Arrived {
        request,
        in_parts,
        upgrade,
        peer: asking_peer,
        answer,
        gone: asking_gone,
    } = arrived;
    let gone = Arc::clone(&asking_gone);
    let body = in_parts.map_or_else(RequestBody::nothing, |body| {
        let of_request = OfRequest {
            gone,
            unread: asking_peer.unread.clone(),
        };
        RequestBody::new(body.url, body.body, of_request)
    });
    let peer = Arc::clone(&asking_peer);
    let waiting = Waiting::new(answer, asking_gone, asking_peer, upgrade);
    let opened = handles::opened(Arc::new(Asked::new(waiting, body)));
    let came = shapes::came_of(request);
    shapes::arrived_request(opened, &came, &peer)
}

/// The ends of the servers that listen.
pub(super) fn finishing() -> Vec<Arc<Finishing>> {
    all().clone()
}

/// The message of the panic for the use of a server that was stopped.
const STOPPED: &str = "the server was stopped";

/// Stops the server of a `Held` if it listens, when the last reference to that went.
pub(crate) fn unused(held: u64) {
    if let Some(found) = handles::take_back::<Server>(held) {
        found.stop();
    }
}

impl Server {
    /// Takes no more connections, and ends those that are open.
    fn stop(&self) {
        all().retain(|open| !Arc::ptr_eq(open, &self.finishing));
        self.stopped.stop();
    }
}

/// `HttpServer.stop_server(server)`: stops listening and ends its connections. Stopping a server that
/// was stopped is a panic.
#[must_use]
pub fn stop(server: u64) -> Pair {
    let Some(found) = handles::close::<Server>(server) else {
        return failure::raised(STOPPED);
    };
    found.stop();
    // The address is free again when `stop` gives back, as on JavaScript: the task that owns the
    // socket may run on another thread.
    let taking = found
        .taking
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(taking) = taking {
        drop(reactor::wait_unpin(Work::Request, taking));
    }
    results::unit()
}
