//! A connection of HTTP/2 that requests share.

use std::future::{self, Future};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_io::reactor;
use hyper::body::Incoming;
use hyper::client::conn::TrySendError;
use hyper::client::conn::http2;
use hyper::{HeaderMap, Request, Response};
use tokio::io::{AsyncRead, AsyncWrite};

use super::opening::{MOST_HEADER, MOST_HEADERS};
use super::together::{Heard, Ride, Together};
use crate::executor::Reactor;
use crate::io::Io;
use crate::outgoing::Outgoing;
use crate::problems::{self, HttpProblem};

/// How much of all answers together may be on the way or wait here for the program: as much as the protocol allows. Each
/// answer has a limit of its own, 2 MB. If they had less room together than each alone, some that the program does not
/// read yet would keep every other one from coming.
const TOGETHER: u32 = 0x7fff_ffff;

/// How much of the head of an answer is read. That is more than an answer may have, because h2 ends the connection, and
/// with it all other requests, for a head that is four times as large as this.
const READ_OF_HEAD: u32 = 256 * 1024;

/// Whether an answer has more in its head than one over HTTP/1.1 may have. Only its own request fails.
pub(super) fn is_too_large(headers: &HeaderMap) -> bool {
    let around = ": \r\n".len();
    let size: usize = headers
        .iter()
        .map(|(name, value)| name.as_str().len() + value.len() + around)
        .sum();
    size > MOST_HEADER || headers.len() > MOST_HEADERS
}

/// How many requests the server allows at once, which it can change at any time.
type Most = Arc<dyn Fn() -> usize + Send + Sync>;

/// A handle of the connection, for one request if it has a place.
pub(super) struct Shared {
    sender: http2::SendRequest<Outgoing>,
    together: Arc<Together>,
    most: Most,
    ride: Option<Ride>,
}

/// The handshake of HTTP/2, for a first request. The connection runs on the threads of the reactor.
pub(super) async fn begin<S>(stream: S) -> Result<Shared, HttpProblem>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let together = Arc::new(Together::default());
    let stream = Io(Heard::new(stream, &together));
    let mut builder = http2::Builder::new(Reactor);
    builder
        .initial_connection_window_size(TOGETHER)
        .max_header_list_size(READ_OF_HEAD);
    let (sender, connection) = builder
        .handshake(stream)
        .await
        .map_err(|error| problems::of_hyper(&error))?;
    let connection = Arc::new(Mutex::new(connection));
    let running = Arc::clone(&connection);
    drop(reactor::tokio().spawn(future::poll_fn(move |context| {
        let mut running = running.lock().unwrap_or_else(PoisonError::into_inner);
        Pin::new(&mut *running).poll(context).map(drop)
    })));
    let most = move || {
        let connection = connection.lock().unwrap_or_else(PoisonError::into_inner);
        connection.current_max_send_streams()
    };
    let ride = together.place(usize::MAX);
    Ok(Shared {
        sender,
        together,
        most: Arc::new(most),
        ride,
    })
}

impl Shared {
    /// Sends `request`, and waits for the head of the answer.
    pub(super) async fn send(
        &mut self,
        request: Request<Outgoing>,
    ) -> Result<Response<Incoming>, TrySendError<Request<Outgoing>>> {
        let answered = self.sender.try_send_request(request).await;
        if let Some(ride) = &self.ride {
            ride.is_answered();
        }
        answered
    }

    /// Whether the connection takes no more requests, now and later.
    pub(super) fn is_over(&self) -> bool {
        self.sender.is_closed() || self.together.is_silent()
    }

    /// Another handle with a place for one request more, unless the server allows no more at once.
    pub(super) fn for_one_more(&self) -> Option<Shared> {
        let ride = self.together.place((self.most)())?;
        Some(Shared {
            ride: Some(ride),
            ..self.for_others()
        })
    }

    /// A handle without a place.
    pub(super) fn for_others(&self) -> Shared {
        Shared {
            sender: self.sender.clone(),
            together: Arc::clone(&self.together),
            most: Arc::clone(&self.most),
            ride: None,
        }
    }

    /// How many requests the server allows at once.
    pub(super) fn most(&self) -> usize {
        (self.most)()
    }

    /// Whether `other` is a handle of the same connection.
    pub(super) fn is_same(&self, other: &Shared) -> bool {
        Arc::ptr_eq(&self.together, &other.together)
    }

    /// The next part of an answer did not come in time.
    pub(super) fn is_late(&self) {
        if let Some(ride) = &self.ride {
            ride.is_late();
        }
    }
}
