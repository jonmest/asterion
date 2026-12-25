//! The connections of the client, which calls to the same server share, and calls on them.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use asterion_runtime_http::shared::Address;
use asterion_runtime_io::machine::clock::Moment;
use asterion_runtime_io::places::Seat;
use asterion_runtime_io::{race, reactor};
use bytes::Bytes;
use h2::client::{self, SendRequest};
use http::{HeaderMap, HeaderValue, Method, Request, Version};
use tokio::sync::{Mutex as Lock, mpsc, watch};
use tokio::time::{self, Instant};

use crate::alive;
use crate::calls::coming::{self, Reader};
use crate::calls::sending::{self, Body, State};
use crate::calls::{Around, Call};
use crate::status::{self, Status};
use crate::times;

/// How many bytes of an answer, and of all answers of a connection, may come before the program
/// takes them.
const WINDOW: u32 = 1024 * 1024;
const CONNECTION_WINDOW: u32 = 4 * 1024 * 1024;

/// How large the headers of an answer may be.
const HEADERS: u32 = 16 * 1024;

/// How many connections to one server there are at most. Another one begins when the server lets the
/// others have no more calls.
const CONNECTIONS: usize = 8;

/// How long connecting to a server may take, if the call has more time.
const CONNECTING: Duration = Duration::from_secs(20);

/// How much longer than its caller a server works at least on a call that nobody breaks off.
const LATER: Duration = Duration::from_millis(100);

/// What a call begins with.
pub(crate) struct Asked {
    pub(crate) address: Address,
    pub(crate) path: String,
    pub(crate) headers: HeaderMap,
    /// How long the call may take. Then it fails.
    pub(crate) limit: Option<Duration>,
    /// How long the task waits that calls, which is cancelled then.
    pub(crate) waits: Option<Duration>,
    pub(crate) most: usize,
}

/// A connection that takes calls.
#[derive(Clone)]
struct Connection {
    sender: SendRequest<Bytes>,
    open: Arc<Seat>,
    /// When a call got it last.
    used: Moment,
}

/// The connections to one server. Who needs a new one makes it while the others wait.
type Kept = Arc<Lock<Vec<Connection>>>;

/// The connections, by what they can be shared for.
static KEPT: Mutex<BTreeMap<String, Kept>> = Mutex::new(BTreeMap::new());

/// Begins a call.
pub(crate) async fn open(asked: Asked) -> Result<Call, Status> {
    let deadline = asked
        .limit
        .and_then(|limit| Instant::now().checked_add(limit));
    match deadline {
        Some(deadline) => time::timeout_at(deadline, begin(asked, Some(deadline)))
            .await
            .unwrap_or_else(|_| Err(Status::late())),
        None => begin(asked, None).await,
    }
}

async fn begin(asked: Asked, deadline: Option<Instant>) -> Result<Call, Status> {
    let origin = asked.address.origin();
    let kept = {
        let mut all = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(all.entry(origin).or_default())
    };
    let request = request(&asked, deadline)?;
    // A connection can end just when a call begins on it. Nothing of the call was sent then, so it
    // goes on another one.
    let mut tries = 0;
    loop {
        tries += 1;
        let mut connection = connection(&kept, &asked.address).await?;
        match connection.sender.send_request(request.clone(), false) {
            Ok((answer, stream)) => {
                let telling = Arc::new(watch::Sender::new(State::Open));
                let (sender, receiver) = mpsc::channel(1);
                let body = Body::Request(stream);
                let sending = sending::run(body, receiver, Arc::clone(&telling));
                drop(reactor::tokio().spawn(sending));
                let around = Around {
                    telling,
                    deadline,
                    busy: connection.open.another(),
                    place: None,
                };
                return Ok(Call::new(
                    Reader::of_answer(answer, asked.most),
                    sender,
                    around,
                ));
            }
            Err(error) if tries > 2 => return Err(Status::of_h2(&error).never_begun()),
            Err(_) => {}
        }
    }
}

/// The request of a call.
fn request(asked: &Asked, deadline: Option<Instant>) -> Result<Request<()>, Status> {
    let wrong = |what: &str| Status::new(status::INTERNAL, format!("{what} cannot be sent"));
    let mut headers = asked.headers.clone();
    let own = [
        ("content-type", "application/grpc"),
        ("te", "trailers"),
        ("grpc-accept-encoding", "gzip"),
    ];
    for (name, value) in own {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if !headers.contains_key("user-agent") {
        let agent = HeaderValue::from_static("grpc-asterion");
        headers.insert("user-agent", agent);
    }
    let left = deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
    // The task is cancelled first, so that `async.timeout` ends as such, and not with the status of a
    // server whose clock is a little faster.
    let waits = asked.waits.map(|waits| waits + (waits / 10).max(LATER));
    if let Some(left) = left.into_iter().chain(waits).min() {
        let left = HeaderValue::from_str(&times::written(left));
        headers.insert(times::HEADER, left.map_err(|_| wrong("the time"))?);
    }
    let request = Request::builder()
        .method(Method::POST)
        .version(Version::HTTP_2)
        .uri(asked.address.url(&asked.path))
        .body(());
    let mut request = request.map_err(|_| wrong("the name of the method"))?;
    *request.headers_mut() = headers;
    Ok(request)
}

/// A connection for a call: one that has room, or a new one. When there are as many as there may
/// be, the call waits in `h2` until another one of its connection ends.
async fn connection(kept: &Kept, address: &Address) -> Result<Connection, Status> {
    let mut connections = kept.lock().await;
    connections.retain_mut(|connection| !connection.is_closed() && !connection.is_forgotten());
    let is_full = connections.len() >= CONNECTIONS;
    let most_room = connections
        .iter_mut()
        .max_by_key(|connection| connection.room());
    if let Some(found) = most_room
        && (found.room() > 0 || is_full)
    {
        found.used = Moment::now();
        return Ok(found.clone());
    }
    let made = connect(address).await?;
    connections.push(made.clone());
    Ok(made)
}

impl Connection {
    /// How many more calls the server lets it have at once.
    fn room(&self) -> usize {
        let most = self.sender.current_max_send_streams();
        most.saturating_sub(self.open.count())
    }

    /// Whether it had no call for so long that it should have been closed: a machine that sleeps does not do that.
    fn is_forgotten(&self) -> bool {
        self.open.count() == 0 && self.used.elapsed() > alive::UNUSED_TIME
    }

    fn is_closed(&mut self) -> bool {
        let mut context = Context::from_waker(Waker::noop());
        matches!(self.sender.poll_ready(&mut context), Poll::Ready(Err(_)))
    }
}

/// Connects to a server. The connection runs on the threads of the reactor.
async fn connect(address: &Address) -> Result<Connection, Status> {
    let unavailable = |text: String| Status::new(status::UNAVAILABLE, text).never_begun();
    let connecting = async {
        let stream = address.connect().await;
        let stream = stream.map_err(|problem| unavailable(problem.to_string()))?;
        // Without it, the connection works as well, but nobody notices for long that it is broken.
        drop(alive::watch(stream.tcp()));
        client::Builder::new()
            .initial_window_size(WINDOW)
            .initial_connection_window_size(CONNECTION_WINDOW)
            .data_frame_budget(coming::budget(CONNECTION_WINDOW))
            .max_header_list_size(HEADERS)
            .enable_push(false)
            .handshake(stream)
            .await
            .map_err(|error| unavailable(format!("the server does not speak HTTP/2: {error}")))
    };
    let made = time::timeout(CONNECTING, connecting).await;
    let late = || unavailable("the server did not answer".to_owned());
    let (sender, mut connection) = made.map_err(|_| late())??;
    let open = Seat::alone();
    let pings = connection.ping_pong();
    let of_connection = Arc::clone(&open);
    drop(reactor::tokio().spawn(async move {
        let over = async {
            alive::over(pings, &of_connection, alive::OF_A_CLIENT).await;
        };
        drop(race::unless(connection, over).await);
    }));
    let used = Moment::now();
    Ok(Connection { sender, open, used })
}
