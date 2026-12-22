//! Servers: listening, the connections of clients, and the calls that come on them.

use std::collections::BTreeMap;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_http::shared::Connection;
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::race::{self, Stopper};
use asterion_runtime_io::{addresses, reactor};
use bytes::Bytes;
use h2::RecvStream;
use h2::server::{self, SendResponse};
use http::{HeaderMap, HeaderValue, Method, Request, Response, StatusCode};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex as Lock, Semaphore, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{self, Instant};

use crate::alive::{self, Busy, Open, Over};
use crate::calls::{self, Around, Call, Coming, Side};
use crate::frames::Reader;
use crate::sending::{self, Answer, Body, Part, State};
use crate::shapes::{Arrived, Settings};
use crate::status::{self, Status};
use crate::times;

/// How many calls a client can have open at once on a connection. It waits with more.
const CALLS_OF_CONNECTION: u32 = 100;

/// How many bytes of a call, and of all calls of a connection, may come before the program takes
/// them.
const WINDOW: u32 = 256 * 1024;
const CONNECTION_WINDOW: u32 = 1024 * 1024;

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
    most: usize,
    calls: Arc<Semaphore>,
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
        taking: Mutex::new(None),
    });
    let shared = Shared {
        most: settings.most,
        calls: Arc::new(Semaphore::new(places(settings.calls))),
        queue: sender,
    };
    let taking = take(listener, settings, Arc::new(shared), Arc::clone(&server));
    let taking = reactor::tokio().spawn(race::unless(taking, server.stopped.stopped()));
    *server.taking.lock().unwrap_or_else(PoisonError::into_inner) = Some(taking);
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
    let mut taking = removed
        .taking
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    taking.take()
}

impl Server {
    /// The next call, or `None` when the server was stopped.
    pub(crate) async fn next(&self) -> Option<Came> {
        let taking = async { self.queue.lock().await.recv().await };
        race::unless(taking, self.stopped.stopped()).await.flatten()
    }
}

/// Takes the connections of a listener, each into a task of Tokio.
async fn take(listener: TcpListener, settings: Settings, shared: Arc<Shared>, server: Arc<Server>) {
    let places = Arc::new(Semaphore::new(places(settings.connections)));
    loop {
        let Ok(place) = Arc::clone(&places).acquire_owned().await else {
            return;
        };
        let Ok((stream, peer)) = listener.accept().await else {
            time::sleep(AFTER_A_REFUSAL).await;
            continue;
        };
        let keys = settings.keys.clone();
        let shared = Arc::clone(&shared);
        let connection = async move {
            let from = addresses::text(peer);
            let (stream, client) = match keys {
                Some(keys) => match keys.accept(stream).await {
                    Some((stream, client)) => (stream, client),
                    None => return,
                },
                None => (plain(stream), None),
            };
            serve(stream, &from, client.as_deref(), &shared).await;
        };
        let stopped = server.stopped.stopped();
        drop(reactor::tokio().spawn(async move {
            race::unless(connection, stopped).await;
            drop(place);
        }));
    }
}

fn plain(stream: TcpStream) -> Connection {
    drop(stream.set_nodelay(true));
    Connection::Plain(stream)
}

/// Takes the calls of a connection until one of the sides ends it.
async fn serve(stream: Connection, from: &str, client: Option<&str>, shared: &Shared) {
    let mut builder = server::Builder::new();
    builder
        .max_concurrent_streams(CALLS_OF_CONNECTION)
        .initial_window_size(WINDOW)
        .initial_connection_window_size(CONNECTION_WINDOW)
        .max_header_list_size(HEADERS);
    let Ok(Ok(mut connection)) = time::timeout(PATIENCE, builder.handshake(stream)).await else {
        return;
    };
    let open = Open::default();
    let mut over = Over::Gone;
    {
        let pings = connection.ping_pong();
        let ending = async {
            over = alive::over(pings, &open).await;
        };
        let mut calls = pin!(calls_of(&mut connection, &open, (from, client), shared));
        if race::unless(calls.as_mut(), ending).await.is_some() {
            return;
        }
    }
    if over == Over::Unused {
        // The client hears that it should not begin more calls, and closes the connection.
        connection.graceful_shutdown();
        let calls = calls_of(&mut connection, &open, (from, client), shared);
        drop(time::timeout(PATIENCE, calls).await);
    }
}

async fn calls_of(
    connection: &mut server::Connection<Connection, Bytes>,
    open: &Open,
    peer: (&str, Option<&str>),
    shared: &Shared,
) {
    while let Some(Ok((request, answer))) = connection.accept().await {
        arrived(request, answer, peer, (open.another(), shared));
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
    if parts.method != Method::POST || !calls::is_grpc(&parts.headers) {
        let mut response = Response::new(());
        *response.status_mut() = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        drop(answer.send_response(response, true));
        return;
    }
    let (sender, receiver) = mpsc::channel(1);
    let telling = Arc::new(watch::Sender::new(State::Open));
    let is_small = accepts_gzip(&parts.headers);
    let body_of_answer = Body::Answer(Answer {
        respond: answer,
        stream: None,
        is_small,
    });
    let sending = sending::run(body_of_answer, receiver, Arc::clone(&telling));
    drop(reactor::tokio().spawn(sending));
    let place = Arc::clone(&shared.calls).try_acquire_owned();
    let limit = parts.headers.get(times::HEADER);
    let limit = limit.map(|limit| limit.to_str().ok().and_then(times::read));
    let refusal = if place.is_err() {
        Some(Status::new(
            status::UNAVAILABLE,
            "the server has too many calls",
        ))
    } else if limit == Some(None) {
        let text = "the header `grpc-timeout` cannot be read";
        Some(Status::new(status::INVALID_ARGUMENT, text))
    } else {
        unknown_encoding(&parts.headers)
    };
    if let Some(refusal) = refusal {
        // Nothing was sent yet, so there is room for it.
        drop(sender.try_send(Part::End(Some(Box::new(refusal)))));
        return;
    }
    let limit = limit.flatten();
    let around = Around {
        telling,
        deadline: limit.and_then(|limit| Instant::now().checked_add(limit)),
        busy,
        place: place.ok(),
    };
    let reader = Box::new(Reader::new(body, shared.most));
    let coming = Coming::Messages(reader, HeaderMap::new(), Side::Request);
    let came = Came {
        arrived: Arrived {
            path: parts.uri.path().to_owned(),
            headers: parts.headers,
            limit,
            from: peer.0.to_owned(),
            client: peer.1.map(str::to_owned),
            is_small,
        },
        call: Call::new(coming, sender, around),
    };
    drop(shared.queue.send(came));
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
