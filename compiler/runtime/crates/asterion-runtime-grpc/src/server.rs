//! Servers: listening, the connections of clients, and the calls that come on them.

use std::collections::BTreeMap;
use std::future;
use std::net::SocketAddr;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant as Beginning};

use asterion_runtime_http::shared::Connection;
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::places::{Busy, Place, Places, Seat};
use asterion_runtime_io::race::{self, Stopper};
use asterion_runtime_io::{addresses, reactor, told};
use bytes::Bytes;
use h2::server::{self, SendResponse};
use h2::{Reason, RecvStream};
use http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex as Lock, Semaphore, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{self, Instant};

use crate::alive::{self, Over};
use crate::calls::coming::{self, Reader};
use crate::calls::sending::{self, Answer, Body, Part, State};
use crate::calls::untaken::Untaken;
use crate::calls::{Around, Call, Counted};
use crate::ending::{self, Ending};
use crate::shapes::{Arrived, Settings};
use crate::status::{self, Status};
use crate::times;

/// How many bytes of a call may come before the program takes them. All calls of a connection together have as many times
/// this as there may be calls. With less, some that the program does not read yet would keep those of all others from
/// coming, and behind a proxy the others are those of other people.
const WINDOW: u32 = 256 * 1024;

/// The largest room that HTTP/2 has.
const LARGEST: u32 = 0x7fff_ffff;

/// How many bytes in the smallest messages may be on their way through `h2`.
const SMALL: u32 = 4 * WINDOW;

/// How large the headers of a call may be.
const HEADERS: u32 = 16 * 1024;

/// How long a client may take to begin with HTTP/2, and to leave when it is told to.
const PATIENCE: Duration = Duration::from_secs(10);

/// How long the server waits before it takes connections again after the system refused one.
const AFTER_A_REFUSAL: Duration = Duration::from_millis(50);

/// A server that listens.
pub(crate) struct Server {
    queue: Lock<mpsc::UnboundedReceiver<Came>>,
    stopped: Stopper,
    /// Its end when the program is asked to stop.
    ending: Arc<Ending>,
    /// The task that takes connections and owns the socket that listens.
    taking: Mutex<Option<JoinHandle<Option<()>>>>,
}

/// A call that came, until the program takes it.
pub(crate) struct Came {
    pub(crate) arrived: Arrived,
    pub(crate) call: Call,
}

/// What the connections of a server share.
struct Shared {
    most_bytes: usize,
    /// How many calls a client can have open at once on a connection. It waits with more.
    most_calls: u32,
    calls: Arc<Semaphore>,
    untaken: Arc<Untaken>,
    queue: mpsc::UnboundedSender<Came>,
}

/// The servers that listen, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Server>>> = Mutex::new(BTreeMap::new());

/// Starts to take calls, and gives back the number of the server and its address.
pub(crate) fn begin(listener: TcpListener, settings: Settings) -> (u64, String) {
    let address = listener.local_addr().map(addresses::text);
    let address = address.unwrap_or_default();
    let (sender, queue) = mpsc::unbounded_channel();
    let server = Arc::new(Server {
        queue: Lock::new(queue),
        stopped: Stopper::new(),
        ending: ending::of_server(&address, settings.ends_within, &settings.notices),
        taking: Mutex::new(None),
    });
    let shared = Shared {
        most_bytes: settings.most_bytes,
        most_calls: u32::try_from(settings.most_calls)
            .unwrap_or(u32::MAX)
            .max(1),
        calls: Arc::new(Semaphore::new(places(settings.most))),
        untaken: Arc::default(),
        queue: sender,
    };
    let taking = Taking {
        address: address.clone(),
        settings,
        shared: Arc::new(shared),
        server: Arc::clone(&server),
    };
    let taking = race::unless(taking.run(listener), server.stopped.stopped());
    let taking = reactor::tokio().spawn(taking);
    *server.taking.lock().unwrap_or_else(PoisonError::into_inner) = Some(taking);
    told::ready();
    let number = handles::number(Handle::GrpcServer);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, server);
    (number, address)
}

fn places(count: usize) -> usize {
    count.clamp(1, Semaphore::MAX_PERMITS)
}

/// The server with the number, if it was not stopped.
pub(crate) fn find(number: u64) -> Option<Arc<Server>> {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.get(&number).map(Arc::clone)
}

/// What owned the socket of a server that was stopped. Once it ended, the address is free again.
pub(crate) type Stopping = JoinHandle<Option<()>>;

/// Stops a server. `None` if it was stopped already.
pub(crate) fn stop(number: u64) -> Option<Stopping> {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number)?;
    removed.stopped.stop();
    ending::forget(&removed.ending);
    let mut taking = removed
        .taking
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    taking.take()
}

impl Server {
    /// The next call, or `None` when the server was stopped. When the system asks the program to stop,
    /// no more calls come, and this waits until the program is stopped as well.
    pub(crate) async fn next(&self) -> Option<Came> {
        let taking = async {
            match self.queue.lock().await.recv().await {
                Some(came) => Some(came),
                None => future::pending().await,
            }
        };
        race::unless(taking, self.stopped.stopped()).await.flatten()
    }
}

/// What takes the connections of a server.
struct Taking {
    address: String,
    settings: Settings,
    shared: Arc<Shared>,
    server: Arc<Server>,
}

impl Taking {
    /// Takes the connections of a listener, each into a task of Tokio. When the program ends, those that wait in the
    /// system are the last ones.
    async fn run(self, listener: TcpListener) {
        let Settings { most, notices, .. } = &self.settings;
        let mut places = Places::new(*most, &self.address, notices);
        let ending = &self.server.ending;
        let coming = async {
            while let Some(free) = places.next(&listener).await {
                match listener.accept().await {
                    Ok((stream, peer)) => {
                        let place = (places.taken(free), ending::opened(ending));
                        self.begin(stream, peer, place);
                    }
                    Err(error) => {
                        places.refused(&error);
                        time::sleep(AFTER_A_REFUSAL).await;
                    }
                }
            }
        };
        race::unless(coming, ending.end.leaves()).await;
        for (one, open) in ending::last_connections(ending, listener) {
            let Some(free) = places.last().await else {
                return;
            };
            self.begin(one.stream, one.peer, (places.taken(free), open));
        }
    }

    /// Takes the calls of a connection in a task of Tokio.
    fn begin(&self, stream: TcpStream, peer: SocketAddr, place: (Place, ending::Open)) {
        let keys = self.settings.keys.clone();
        let shared = Arc::clone(&self.shared);
        let ending = Arc::clone(&self.server.ending);
        let seat = place.0.seat();
        let began = Beginning::now();
        let connection = async move {
            let from = addresses::text(peer);
            let (stream, client) = match keys {
                Some(keys) => {
                    let greeting = keys.accept(stream);
                    let asked =
                        race::either(ending.end.asked_on(|| Some(began.elapsed())), seat.leaves());
                    let greeted = race::unless(greeting, asked).await;
                    match greeted.flatten() {
                        Some((stream, client)) => (stream, client),
                        None => return,
                    }
                }
                None => (plain(stream), None),
            };
            let peer = (from.as_str(), client.as_deref());
            serve(stream, began, peer, &shared, (&ending, &seat)).await;
        };
        let stopped = self.server.stopped.stopped();
        drop(reactor::tokio().spawn(async move {
            Box::pin(race::unless(connection, stopped)).await;
            drop(place);
        }));
    }
}

fn plain(stream: TcpStream) -> Connection {
    drop(stream.set_nodelay(true));
    Connection::Plain(stream)
}

/// Takes the calls of a connection, with the time at which it began, until one of the sides ends it.
async fn serve(
    stream: Connection,
    began: Beginning,
    peer: (&str, Option<&str>),
    shared: &Shared,
    around: (&Ending, &Arc<Seat>),
) {
    let (ending, seat) = around;
    let mut builder = server::Builder::new();
    builder
        .max_concurrent_streams(shared.most_calls)
        .initial_window_size(WINDOW)
        .initial_connection_window_size(shared.most_calls.saturating_mul(WINDOW).min(LARGEST))
        .data_frame_budget(coming::budget(SMALL))
        .max_header_list_size(HEADERS);
    let greeting = time::timeout(PATIENCE, builder.handshake(stream));
    let asked = race::either(ending.end.asked_on(|| Some(began.elapsed())), seat.leaves());
    let greeting = race::unless(greeting, asked).await;
    let Some(Ok(Ok(mut connection))) = greeting else {
        return;
    };
    let mut over = Over::Unused;
    {
        let pings = connection.ping_pong();
        let end = async {
            let alive = alive::over(pings, || seat.is_busy(), alive::OF_A_SERVER);
            // Its first call can still be on its way after the greeting.
            let asked = ending
                .end
                .asked_on(|| seat.is_unused().then(|| began.elapsed()));
            let asked = race::either(asked, seat.leaves());
            if let Some(why) = race::unless(alive, asked).await {
                over = why;
            }
        };
        let mut calls = pin!(calls_of(&mut connection, seat, peer, shared));
        if race::unless(calls.as_mut(), end).await.is_some() {
            return;
        }
    }
    if over == Over::Unused {
        // The client hears that it should not begin more calls, and the connection ends with those
        // that run. A client that is gone does not hear it.
        connection.graceful_shutdown();
        let without_calls = async {
            loop {
                time::sleep(PATIENCE).await;
                if !seat.is_busy() {
                    return;
                }
            }
        };
        let calls = calls_of(&mut connection, seat, peer, shared);
        race::unless(calls, without_calls).await;
    }
}

async fn calls_of(
    connection: &mut server::Connection<Connection, Bytes>,
    seat: &Arc<Seat>,
    peer: (&str, Option<&str>),
    shared: &Shared,
) {
    while let Some(Ok((request, answer))) = connection.accept().await {
        arrived(request, answer, peer, (seat.another(), shared));
    }
}

/// Gives a call to the program, or answers it when it is not one of gRPC or there are too many.
fn arrived(
    request: Request<RecvStream>,
    mut answer: SendResponse<Bytes>,
    peer: (&str, Option<&str>),
    around: (Busy, &Shared),
) {
    let (busy, shared) = around;
    let (parts, body) = request.into_parts();
    if parts.method != Method::POST || !coming::is_grpc(&parts.headers) {
        let mut response = Response::new(());
        *response.status_mut() = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        drop(answer.send_response(response, true));
        return;
    }
    let Ok(place) = Arc::clone(&shared.calls).try_acquire_owned() else {
        // This says that nothing of the call was done, so a client can make it again by itself.
        answer.send_reset(Reason::REFUSED_STREAM);
        shared.untaken.make_room();
        return;
    };
    let (sender, receiver) = mpsc::channel(1);
    let telling = Arc::new(watch::Sender::new(State::Open));
    let is_small = accepts_gzip(&parts.headers);
    let body_of_answer = Body::Answer(Answer {
        respond: answer,
        stream: None,
        is_small,
        untaken: Arc::clone(&shared.untaken),
        place: Some(place),
    });
    // Its end is sent also when the program is done with the call.
    let sending = sending::run(
        body_of_answer,
        receiver,
        Arc::clone(&telling),
        future::pending(),
    );
    drop(reactor::tokio().spawn(sending));
    let limit = match limit(&parts.headers) {
        Ok(limit) => limit,
        Err(refusal) => {
            // Nothing was sent yet, so there is room for it.
            drop(sender.try_send(Part::End(Some(Box::new(refusal)))));
            return;
        }
    };
    let around = Around {
        telling,
        deadline: limit.and_then(|limit| Instant::now().checked_add(limit)),
        counted: Counted::ByServer { _busy: busy },
        closed: Stopper::new(),
    };
    let came = Came {
        arrived: Arrived {
            path: parts.uri.path().to_owned(),
            headers: parts.headers,
            limit,
            from: peer.0.to_owned(),
            client: peer.1.map(str::to_owned),
            is_small,
        },
        call: Call::new(Reader::of_request(body, shared.most_bytes), sender, around),
    };
    drop(shared.queue.send(came));
}

/// How long the client waits for a call, or the refusal of one with headers that cannot be read.
fn limit(headers: &HeaderMap) -> Result<Option<Duration>, Status> {
    let limit = headers.get(times::HEADER);
    let limit = limit.map(|limit| limit.to_str().ok().and_then(times::read));
    if limit == Some(None) {
        let text = "the header `grpc-timeout` cannot be read";
        return Err(Status::new(status::INVALID_ARGUMENT, text));
    }
    unknown_encoding(headers).map_or(Ok(limit.flatten()), Err)
}

/// Whether the messages of the answer are made smaller: if those of the request are, and the client
/// reads such ones.
fn accepts_gzip(headers: &HeaderMap) -> bool {
    let accepted = headers.get_all("grpc-accept-encoding").iter();
    let mut accepted = accepted.filter_map(|value| value.to_str().ok());
    headers
        .get("grpc-encoding")
        .is_some_and(|used| used == "gzip")
        && accepted.any(|value| value.split(',').any(|name| name.trim() == "gzip"))
}

/// The refusal of a call whose messages are made smaller in a way that the library does not know.
fn unknown_encoding(headers: &HeaderMap) -> Option<Status> {
    let encoding = headers.get("grpc-encoding")?;
    if encoding == "gzip" || encoding == "identity" {
        return None;
    }
    let text = "the messages are made smaller in another way than with gzip";
    let mut refusal = Status::new(status::UNIMPLEMENTED, text);
    let known = HeaderValue::from_static("gzip");
    refusal.trailers.insert("grpc-accept-encoding", known);
    Some(refusal)
}
