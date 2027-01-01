//! How a call of the client begins.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_http::shared::Address;
use asterion_runtime_io::race::Stopper;
use asterion_runtime_io::reactor;
use http::{HeaderMap, HeaderValue, Method, Request, Version};
use tokio::sync::{mpsc, watch};
use tokio::time::{self, Instant};

use crate::calls::coming::Reader;
use crate::calls::sending::{self, Body, State};
use crate::calls::{Around, Call, Counted};
use crate::client::connections::Server;
use crate::status::{self, Status};
use crate::times;

/// How much longer than its caller a server works at least on a call that nobody breaks off.
const LATER: Duration = Duration::from_millis(100);

/// What a call begins with.
pub(crate) struct Asked {
    pub(crate) address: Arc<Address>,
    pub(crate) path: String,
    pub(crate) headers: HeaderMap,
    /// How long the call may take. Then it fails.
    pub(crate) limit: Option<Duration>,
    /// How long the task waits that calls, which is cancelled then.
    pub(crate) waits: Option<Duration>,
    pub(crate) most: usize,
}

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
    let Asked {
        address,
        path,
        headers,
        limit: _,
        waits,
        most,
    } = asked;
    let server = Server::of(&address);
    let request = request(&address, &path, headers, deadline, waits)?;
    // A connection can end just when a call begins on it. Nothing of the call was sent then, so it
    // goes on another one.
    let mut tries = 0;
    loop {
        tries += 1;
        let (mut connection, place) = server.place(&address).await?;
        match connection.send_request(request.clone(), false) {
            Ok((answer, stream)) => {
                let telling = Arc::new(watch::Sender::new(State::Open));
                let closed = Stopper::new();
                let (sender, receiver) = mpsc::channel(1);
                let body = Body::Request(stream);
                let sending = sending::run(body, receiver, Arc::clone(&telling), closed.stopped());
                reactor::begin(sending);
                let place = Arc::new(place);
                let of_answer = Arc::downgrade(&place);
                let is_answered = move || {
                    if let Some(place) = of_answer.upgrade() {
                        place.ride.is_answered();
                    }
                };
                let around = Around {
                    telling,
                    deadline,
                    counted: Counted::ByClient(place),
                    closed,
                };
                return Ok(Call::new(
                    Reader::of_answer(answer, most, is_answered),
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
fn request(
    address: &Address,
    path: &str,
    mut headers: HeaderMap,
    deadline: Option<Instant>,
    task_waits: Option<Duration>,
) -> Result<Request<()>, Status> {
    let wrong = |what: &str| Status::new(status::INTERNAL, format!("{what} cannot be sent"));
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
    let waits = task_waits.map(|waits| waits + (waits / 10).max(LATER));
    if let Some(left) = left.into_iter().chain(waits).min() {
        let left = times::header(left).ok_or_else(|| wrong("the time"))?;
        headers.insert(times::HEADER, left);
    }
    let request = Request::builder()
        .method(Method::POST)
        .version(Version::HTTP_2)
        .uri(address.url(path))
        .body(());
    let mut request = request.map_err(|_| wrong("the name of the method"))?;
    *request.headers_mut() = headers;
    Ok(request)
}
