//! What comes on a call. A task of Tokio takes it from the connection as soon as it is there, and the
//! program takes the messages when it wants them.
//!
//! The library for HTTP/2 keeps each frame that nobody took yet by itself, which needs many times the
//! memory of a small message, and it ends a connection with too many of them. Here they are one text of
//! bytes. The other side gets room for more only when the program takes some.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_io::race::{self, Stopper};
use asterion_runtime_io::reactor;
use bytes::Bytes;
use h2::client::ResponseFuture;
use h2::{FlowControl, RecvStream};
use http::{HeaderMap, Response, StatusCode};
use tokio::sync::Notify;

use super::frames::{Message, Waiting};
use crate::status::{self, Status};

/// How many bytes a frame has at least if it holds a whole message.
const SMALLEST_FRAME: usize = 5;

/// What `h2` counts for a frame besides its bytes, at most.
const OF_A_FRAME: usize = 256;

/// What `h2` may count for small frames on a connection with this window: enough for one that is full
/// of the smallest messages, because many can come before the tasks that take them run.
pub(crate) fn budget(window: u32) -> usize {
    usize::try_from(window).unwrap_or(usize::MAX) / SMALLEST_FRAME * OF_A_FRAME
}

/// What came.
pub(crate) enum Came {
    Message(Message),
    /// The end with what says why, shared with later looks.
    End(Arc<Status>),
}

/// What came and was not taken yet.
#[derive(Default)]
struct Inbox {
    held: Mutex<Held>,
    /// Wakes the one who waits for more.
    news: Notify,
    /// Ends the task that fills it.
    unwanted: Stopper,
}

#[derive(Default)]
struct Held {
    /// The first headers of an answer, once they came.
    head: Option<HeaderMap>,
    waiting: Waiting,
    /// Gives the other side room for more.
    room: Option<FlowControl>,
    /// For how many of the waiting bytes it did not get room again.
    kept: usize,
    /// How the call ended, after what is waiting.
    end: Option<Arc<Status>>,
}

/// Reads what comes on a call. When it goes, nothing more is taken from the connection.
pub(crate) struct Reader {
    inbox: Arc<Inbox>,
    /// The most bytes of a message.
    most: usize,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.inbox.unwanted.stop();
    }
}

impl Reader {
    /// Reads a request.
    pub(crate) fn of_request(body: RecvStream, most: usize) -> Reader {
        Reader::filled(most, |inbox| async move {
            let end = inbox.fill(HeaderMap::new(), body).await;
            inbox.end(end.err().unwrap_or_default());
        })
    }

    /// Reads the answer to a call. `is_answered` hears when its first headers came, or its end.
    pub(crate) fn of_answer(
        answer: ResponseFuture,
        most: usize,
        is_answered: impl FnOnce() + Send + 'static,
    ) -> Reader {
        Reader::filled(most, |inbox| async move {
            let answer = answer.await;
            is_answered();
            let end = match answer {
                Ok(answer) => inbox.answer(answer).await,
                Err(error) => Status::of_h2(&error),
            };
            inbox.end(end);
        })
    }

    fn filled<F>(most: usize, fill: impl FnOnce(Arc<Inbox>) -> F) -> Reader
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let inbox = Arc::new(Inbox::default());
        let filling = fill(Arc::clone(&inbox));
        let filling = race::unless(filling, inbox.unwanted.stopped());
        reactor::begin(filling);
        Reader { inbox, most }
    }

    /// The next message, or the end.
    pub(crate) async fn next(&self) -> Came {
        self.when(|held| held.take(self.most)).await
    }

    /// The first headers of an answer, once they came. None come before some ends.
    pub(crate) async fn head(&self) -> HeaderMap {
        let head = |held: &mut Held| {
            let is_over = held.end.is_some();
            held.head.clone().or_else(|| is_over.then(HeaderMap::new))
        };
        self.when(head).await
    }

    /// The first headers of an answer, if they came. They are gone then.
    pub(crate) fn take_head(&self) -> HeaderMap {
        self.inbox.held().head.take().unwrap_or_default()
    }

    /// Waits until `find` finds something.
    async fn when<T>(&self, mut find: impl FnMut(&mut Held) -> Option<T>) -> T {
        loop {
            // What comes in between leaves a mark, with which the next line ends at once.
            if let Some(found) = find(&mut self.inbox.held()) {
                return found;
            }
            self.inbox.news.notified().await;
        }
    }
}

impl Inbox {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes the answer to a call, and gives back how it ended.
    async fn answer(&self, answer: Response<RecvStream>) -> Status {
        let (parts, body) = answer.into_parts();
        let is_whole = parts.headers.contains_key(status::CODE) && body.is_end_stream();
        if is_whole || parts.status != StatusCode::OK || !is_grpc(&parts.headers) {
            if Status::only_headers(&parts.headers) {
                let status = Status::of_answer(&parts.headers, parts.status);
                self.held().head = Some(parts.headers);
                return status;
            }
            let status = Status::of_trailers_filtered(&parts.headers, parts.status);
            self.held().head = Some(parts.headers);
            return status;
        }
        match self.fill(parts.headers, body).await {
            Ok(trailers) => Status::of_trailers(trailers, StatusCode::OK),
            Err(status) => status,
        }
    }

    /// Takes a body to its end, and gives back the headers after it.
    async fn fill(&self, first: HeaderMap, mut body: RecvStream) -> Result<HeaderMap, Status> {
        {
            let mut held = self.held();
            held.head = Some(first);
            held.room = Some(body.flow_control().clone());
        }
        self.news.notify_one();
        while let Some(part) = body.data().await {
            let part = part.map_err(|error| Status::of_h2(&error))?;
            self.held().add(part);
            self.news.notify_one();
        }
        let trailers = body.trailers().await;
        let trailers = trailers.map_err(|error| Status::of_h2(&error))?;
        Ok(trailers.unwrap_or_default())
    }

    fn end(&self, status: Status) {
        self.held().end = Some(Arc::new(status));
        self.news.notify_one();
    }
}

impl Held {
    fn add(&mut self, part: Bytes) {
        let len = part.len();
        self.waiting.add(part);
        self.kept += len;
    }

    /// Takes the next message, or the end. `None` if neither is here.
    fn take(&mut self, most: usize) -> Option<Came> {
        match self.waiting.take(most) {
            Ok(Some(message)) => {
                self.keep_at_most(self.waiting.len());
                Some(Came::Message(message))
            }
            Err(status) => Some(Came::End(Arc::new(status))),
            Ok(None) => match &self.end {
                Some(end) if self.waiting.len() == 0 || end.code != 0 => {
                    Some(Came::End(Arc::clone(end)))
                }
                Some(_) => {
                    let text = "the call ended in the middle of a message";
                    Some(Came::End(Arc::new(Status::new(status::INTERNAL, text))))
                }
                None => {
                    // The message can be longer than the room, and only the rest of it is missing.
                    self.keep_at_most(0);
                    None
                }
            },
        }
    }

    /// Lets the other side send again for all but this many of the waiting bytes.
    fn keep_at_most(&mut self, count: usize) {
        let given = self.kept.saturating_sub(count);
        self.kept -= given;
        if given != 0
            && let Some(room) = &mut self.room
        {
            // A stream that ended needs none.
            room.release_capacity(given).ok();
        }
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bytes::Bytes;

    use super::{Came, Held};
    use crate::status::Status;

    // [PRG-75]
    #[test]
    fn a_call_ends_after_the_messages_that_came_before_its_end() {
        let mut held = Held::default();
        held.add(Bytes::from_static(&[0, 0, 0, 0, 1, 7, 0, 0]));
        held.end = Some(Arc::new(Status::default()));
        assert!(
            matches!(held.take(9), Some(Came::Message(message)) if message.bytes.parts().concat() == [7])
        );
        // Two bytes of another message are left, which is no end in order.
        assert!(matches!(held.take(9), Some(Came::End(status)) if status.code == 13));
    }

    // [PRG-75]
    #[test]
    fn room_is_given_back_for_what_was_taken_and_for_the_rest_of_a_message() {
        let mut held = Held::default();
        held.add(Bytes::from_static(&[
            0, 0, 0, 0, 1, 7, 0, 0, 0, 0, 1, 8, 0, 0,
        ]));
        for kept in [8, 2, 0] {
            held.take(9);
            assert_eq!(held.kept, kept);
        }
        held.add(Bytes::from_static(&[0, 0, 9]));
        assert!(held.take(9).is_none());
        assert_eq!(held.kept, 0);
    }
}
