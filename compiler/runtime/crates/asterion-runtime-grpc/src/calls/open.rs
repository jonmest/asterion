//! Calls that are open, on either side.

use std::future::Future;
use std::mem;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::handles::{Handle, HasHandle};
use asterion_runtime_io::places::Busy;
use asterion_runtime_io::race::{self, Cancel, Stopper};
use http::HeaderMap;
use tokio::sync::Mutex as Lock;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use tokio::time::{self, Instant};

use crate::calls::coming::{Came, Reader};
use crate::calls::sending::Part;
use crate::client::Place;
use crate::headers;
use crate::status::{self, Status};

/// How much earlier than here the time of a call can be up on the other side.
const EARLY: Duration = Duration::from_millis(10);

/// A call.
pub(crate) struct Call {
    /// What comes, which one task at a time reads.
    coming: Lock<Coming>,
    /// Takes what the program sends.
    parts: mpsc::Sender<Part>,
    pub(crate) cancel: Arc<Cancel>,
    /// What the program added to the end of an answer.
    trailers: Mutex<HeaderMap>,
    /// When its time is up.
    deadline: Option<Instant>,
    /// Ends what waits when the program ends the use of the call.
    closed: Stopper,
    counted: Counted,
}

/// What counts a call for its connection, until it is dropped.
pub(crate) enum Counted {
    ByClient(Arc<Place>),
    ByServer { _busy: Busy },
}

/// The state of what comes.
enum Coming {
    Open(Reader),
    /// The end came, and stays, with the first headers of an answer.
    Over(HeaderMap, Arc<Status>),
}

/// How a new call is counted and watched.
pub(crate) struct Around {
    pub(crate) cancel: Arc<Cancel>,
    pub(crate) deadline: Option<Instant>,
    pub(crate) counted: Counted,
    pub(crate) closed: Stopper,
}

impl HasHandle for Call {
    const HANDLE: Handle = Handle::GrpcCall;
    const FIELD: u32 = 1;
}

impl Call {
    /// Ends the use of it. One that is not over is broken off, so the other side sees it.
    pub(crate) fn end(&self) {
        self.closed.stop();
    }

    pub(crate) fn new(reader: Reader, parts: mpsc::Sender<Part>, around: Around) -> Call {
        Call {
            coming: Lock::new(Coming::Open(reader)),
            parts,
            cancel: around.cancel,
            trailers: Mutex::new(HeaderMap::new()),
            deadline: around.deadline,
            closed: around.closed,
            counted: around.counted,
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
            Err(_) => {
                if let Counted::ByClient(place) = &self.counted {
                    place.ride.is_late();
                }
                Err(Status::late())
            }
        }
    }

    /// The end of a call that the other side broke off because its time is up, which can be a
    /// moment before it is up here.
    fn or_late(&self, status: Arc<Status>) -> Arc<Status> {
        let is_late = |deadline: Instant| Instant::now() + EARLY >= deadline;
        if status.code == status::CANCELLED && self.deadline.is_some_and(is_late) {
            Arc::new(Status::late())
        } else {
            status
        }
    }

    /// The next message, or the end.
    pub(crate) async fn receive(&self) -> Came {
        let mut coming = self.coming.lock().await;
        let reader = match &*coming {
            Coming::Open(reader) => reader,
            // A second loop would find nothing without a word.
            Coming::Over(_, status) if status.code == 0 => {
                return Came::End(Arc::new(Status::read_before()));
            }
            Coming::Over(_, status) => return Came::End(Arc::clone(status)),
        };
        let status = match self.in_time(reader.next()).await {
            Ok(Came::Message(message)) => return Came::Message(message),
            Ok(Came::End(status)) => self.or_late(status),
            Err(status) => Arc::new(status),
        };
        *coming = Coming::Over(reader.take_head(), Arc::clone(&status));
        Came::End(status)
    }

    /// The first headers of the answer, once they came.
    pub(crate) async fn head(&self) -> HeaderMap {
        let coming = self.coming.lock().await;
        match &*coming {
            Coming::Open(reader) => self.in_time(reader.head()).await.unwrap_or_default(),
            Coming::Over(head, _) => head.clone(),
        }
    }

    /// Sends a part once the one before went out. False if the other side takes no more.
    pub(crate) async fn send(&self, part: Part) -> bool {
        let sent = self.in_time(self.parts.send(part)).await;
        sent.is_ok_and(|sent| sent.is_ok())
    }

    /// Sends a part if there is room now. `Err` gives the part back when the one before is still
    /// there to be sent.
    pub(crate) fn try_send(&self, part: Part) -> Result<bool, Part> {
        match self.parts.try_send(part) {
            Ok(()) => Ok(true),
            Err(TrySendError::Closed(_)) => Ok(false),
            Err(TrySendError::Full(part)) => Err(part),
        }
    }

    /// Adds headers to the end of the answer.
    pub(crate) fn add_trailers(&self, more: u64) {
        let mut trailers = self.trailers.lock().unwrap_or_else(PoisonError::into_inner);
        headers::add_of(&mut trailers, more);
    }

    /// Takes the headers that were added to the end.
    pub(crate) fn take_trailers(&self) -> HeaderMap {
        mem::take(&mut *self.trailers.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Notes the task that answers this call, or 0 when it ended.
    pub(crate) fn answered_by(&self, task: u64) {
        self.cancel.answered_by(task);
    }
}
