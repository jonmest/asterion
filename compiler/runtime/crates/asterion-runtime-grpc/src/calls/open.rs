//! Calls that are open, on either side, by their numbers.

use std::collections::BTreeMap;
use std::future::Future;
use std::mem;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::places::Busy;
use asterion_runtime_io::race::{self, Stopper};
use http::HeaderMap;
use tokio::sync::{Mutex as Lock, OwnedSemaphorePermit, mpsc, watch};
use tokio::time::{self, Instant};

use crate::calls::coming::{Came, Reader};
use crate::calls::sending::{Part, State, Telling};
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
    /// Counts it for its connection.
    _busy: Busy,
    /// Its place among the calls that a server takes at once, until its answer ends.
    place: Mutex<Option<OwnedSemaphorePermit>>,
}

/// The state of what comes.
enum Coming {
    Open(Reader),
    /// The end came, and stays, with the first headers of an answer.
    Over(HeaderMap, Status),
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
    pub(crate) fn new(reader: Reader, parts: mpsc::Sender<Part>, around: Around) -> Call {
        Call {
            coming: Lock::new(Coming::Open(reader)),
            parts,
            telling: around.telling,
            trailers: Mutex::new(HeaderMap::new()),
            deadline: around.deadline,
            closed: Stopper::new(),
            _busy: around.busy,
            place: Mutex::new(around.place),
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
        let reader = match &*coming {
            Coming::Open(reader) => reader,
            Coming::Over(_, status) => return Came::End(status.clone()),
        };
        let status = match self.in_time(reader.next()).await {
            Ok(Came::Message(message)) => return Came::Message(message),
            Ok(Came::End(status)) => self.or_late(status),
            Err(status) => status,
        };
        *coming = Coming::Over(reader.take_head(), status.clone());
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
        // Whoever hears the end can make the next call at once, and it finds this place.
        if matches!(part, Part::End(_)) {
            drop(
                self.place
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take(),
            );
        }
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
