//! Calls that are open, on either side, by their numbers.

use std::collections::BTreeMap;
use std::future::Future;
use std::mem;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::race::{self, Stopper};
use h2::client::ResponseFuture;
use http::{HeaderMap, StatusCode};
use tokio::sync::{Mutex as Lock, OwnedSemaphorePermit, mpsc, watch};
use tokio::time::{self, Instant};

use crate::alive::Busy;
use crate::frames::{Message, Reader};
use crate::sending::{Part, State, Telling};
use crate::status::{self, Status};

/// How much earlier than here the time of a call can be up on the other side.
const EARLY: Duration = Duration::from_millis(10);

/// A call.
pub(crate) struct Call {
    /// What comes, which one task at a time reads.
    coming: Lock<Coming>,
    /// Takes what the program sends.
    parts: mpsc::Sender<Part>,
    pub(crate) telling: Telling,
    /// What the program added to the end of an answer.
    trailers: Mutex<HeaderMap>,
    /// When its time is up.
    deadline: Option<Instant>,
    /// Ends what waits when the program ends the use of the call.
    closed: Stopper,
    /// Counts it for its connection, and for its server.
    counted: (Busy, Option<OwnedSemaphorePermit>),
}

/// The state of what comes.
pub(crate) enum Coming {
    /// A call of the client whose answer has not begun, with the most bytes of a message.
    Asked(ResponseFuture, usize),
    /// Messages of the other side, and the first headers of an answer.
    Messages(Box<Reader>, HeaderMap, Side),
    /// The end came, and stays.
    Over(HeaderMap, Status),
}

/// Whose messages come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// Those of a request. Its end says nothing more.
    Request,
    /// Those of an answer, with a status at the end.
    Answer,
}

/// What came.
pub(crate) enum Came {
    Message(Message),
    End(Status),
}

/// How a new call is counted and watched.
pub(crate) struct Around {
    pub(crate) telling: Telling,
    pub(crate) deadline: Option<Instant>,
    pub(crate) busy: Busy,
    pub(crate) place: Option<OwnedSemaphorePermit>,
}

/// The calls that are open.
static OPEN: Mutex<BTreeMap<u64, Arc<Call>>> = Mutex::new(BTreeMap::new());

/// Keeps a call, and gives back its number.
pub(crate) fn keep(call: Call) -> u64 {
    let number = handles::number(Handle::GrpcCall);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, Arc::new(call));
    number
}

pub(crate) fn find(number: u64) -> Option<Arc<Call>> {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.get(&number).map(Arc::clone)
}

/// Ends the use of a call. One that is not over is broken off, so the other side sees it.
pub(crate) fn forget(number: u64) {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    let removed = open.remove(&number);
    drop(open);
    if let Some(call) = removed {
        call.closed.stop();
    }
}

impl Call {
    pub(crate) fn new(coming: Coming, parts: mpsc::Sender<Part>, around: Around) -> Call {
        Call {
            coming: Lock::new(coming),
            parts,
            telling: around.telling,
            trailers: Mutex::new(HeaderMap::new()),
            deadline: around.deadline,
            closed: Stopper::new(),
            counted: (around.busy, around.place),
        }
    }

    /// Waits for `work` until the time of the call is up, or the program ends its use.
    async fn in_time<T>(&self, work: impl Future<Output = T>) -> Result<T, Status> {
        let work = race::unless(work, self.closed.stopped());
        let done = match self.deadline {
            Some(deadline) => time::timeout_at(deadline, work).await,
            None => Ok(work.await),
        };
        match done {
            Ok(Some(done)) => Ok(done),
            Ok(None) => Err(Status::over()),
            Err(_) => Err(Status::late()),
        }
    }

    /// The end of a call that the other side broke off because its time is up, which can be a
    /// moment before it is up here.
    fn or_late(&self, status: Status) -> Status {
        let is_late = |deadline: Instant| Instant::now() + EARLY >= deadline;
        if status.code == status::CANCELLED && self.deadline.is_some_and(is_late) {
            Status::late()
        } else {
            status
        }
    }

    /// The next message, or the end.
    pub(crate) async fn receive(&self) -> Came {
        let mut coming = self.coming.lock().await;
        let is_silent = matches!(*coming, Coming::Asked(..));
        let status = match self.in_time(coming.next()).await {
            Ok(Came::Message(message)) => return Came::Message(message),
            Ok(Came::End(status)) => self.or_late(status),
            Err(status) => status,
        };
        if is_silent && status.code == status::DEADLINE_EXCEEDED {
            self.counted.0.doubt();
        }
        coming.over(&status);
        Came::End(status)
    }

    /// The first headers of the answer, once they came.
    pub(crate) async fn head(&self) -> HeaderMap {
        let mut coming = self.coming.lock().await;
        if let Err(status) = self.in_time(coming.begin()).await {
            coming.over(&status);
        }
        match &*coming {
            Coming::Messages(_, head, _) | Coming::Over(head, _) => head.clone(),
            Coming::Asked(..) => HeaderMap::new(),
        }
    }

    /// Sends a part once the one before went out. False if the other side takes no more.
    pub(crate) async fn send(&self, part: Part) -> bool {
        let sent = self.in_time(self.parts.send(part)).await;
        sent.is_ok_and(|sent| sent.is_ok())
    }

    /// Adds headers to the end of the answer.
    pub(crate) fn add_trailers(&self, more: HeaderMap) {
        let mut trailers = self.trailers.lock().unwrap_or_else(PoisonError::into_inner);
        trailers.extend(more);
    }

    /// Takes the headers that were added to the end.
    pub(crate) fn take_trailers(&self) -> HeaderMap {
        mem::take(&mut *self.trailers.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Waits until the call is over, and says whether the other side left.
    pub(crate) fn left(&self) -> impl Future<Output = bool> + use<> {
        let mut state: watch::Receiver<State> = self.telling.subscribe();
        async move {
            let state = state.wait_for(|state| *state != State::Open).await;
            state.is_ok_and(|state| *state == State::Left)
        }
    }
}

impl Coming {
    /// Waits for the first headers of an answer.
    async fn begin(&mut self) {
        let Coming::Asked(answer, most) = self else {
            return;
        };
        let most = *most;
        match answer.await {
            Ok(answer) => {
                let (parts, body) = answer.into_parts();
                *self = if is_grpc(&parts.headers) && parts.status == StatusCode::OK {
                    if parts.headers.contains_key(status::CODE) && body.is_end_stream() {
                        let status = Status::of_trailers(parts.headers.clone(), parts.status);
                        Coming::Over(parts.headers, status)
                    } else {
                        let reader = Box::new(Reader::new(body, most));
                        Coming::Messages(reader, parts.headers, Side::Answer)
                    }
                } else {
                    let status = Status::of_trailers(parts.headers.clone(), parts.status);
                    Coming::Over(parts.headers, status)
                };
            }
            Err(error) => *self = Coming::Over(HeaderMap::new(), Status::of_h2(&error)),
        }
    }

    async fn next(&mut self) -> Came {
        self.begin().await;
        let (reader, side) = match self {
            Coming::Messages(reader, _, side) => (reader, *side),
            Coming::Over(_, status) => return Came::End(status.clone()),
            Coming::Asked(..) => return Came::End(Status::late()),
        };
        match reader.next().await {
            Ok(Some(message)) => Came::Message(message),
            Ok(None) if side == Side::Request => Came::End(Status::default()),
            Ok(None) => {
                let trailers = reader.body.trailers().await;
                let trailers = trailers.map(Option::unwrap_or_default);
                Came::End(match trailers {
                    Ok(trailers) => Status::of_trailers(trailers, StatusCode::OK),
                    Err(error) => Status::of_h2(&error),
                })
            }
            Err(status) => Came::End(status),
        }
    }

    /// Notes the end, and lets go of the stream.
    fn over(&mut self, status: &Status) {
        let head = match self {
            Coming::Messages(_, head, _) | Coming::Over(head, _) => mem::take(head),
            Coming::Asked(..) => HeaderMap::new(),
        };
        *self = Coming::Over(head, status.clone());
    }
}

/// Whether headers say that what follows is gRPC.
pub(crate) fn is_grpc(headers: &HeaderMap) -> bool {
    let kind = headers.get("content-type");
    kind.is_some_and(|kind| {
        let rest = kind.as_bytes().strip_prefix(b"application/grpc");
        rest.is_some_and(|rest| matches!(rest.first(), None | Some(b'+' | b';')))
    })
}
