//! The messages of one connection. One piece of work has it at a time. A connection whose work was
//! dropped in the middle is never used again, because nobody knows what the server still sends.

use std::collections::{BTreeMap, VecDeque};
use std::future::{Future, poll_fn};
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use asterion_runtime_database::{MOST_BYTES, Value};
use asterion_runtime_io::machine::clock::Moment;
use bytes::{Buf, BytesMut};
use postgres_protocol::message::frontend;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::sync::Notify;
use tokio::time;

use super::cursor::Cursor;
use crate::address::Place;
use crate::login::Stream;
use crate::problems::{Gone, Kept, Stage, Trouble};
use crate::wire::{self, Incoming, ServerError, Statement, Status, Unreadable};

/// How many bytes are read at once.
const PIECE: usize = 64 * 1024;

/// A buffer with more than this is given back to the system when the work is done.
const LARGE: usize = 1024 * 1024;

/// How many notifications a connection keeps that nobody asked for.
const NOTIFICATIONS: usize = 1000;

/// What the server needs to know to stop a statement of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Key {
    pub(crate) process: i32,
    pub(crate) secret: i32,
}

/// How a connection was made, so that another one can go the same way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Way {
    pub(crate) place: Place,
    /// The number of the machine, if it is one of the network.
    pub(crate) number: Option<SocketAddr>,
}

/// What other programs sent to the channels of the connection.
#[derive(Debug, Default)]
pub(crate) struct Heard {
    pub(crate) texts: VecDeque<String>,
    /// More came than anybody could want, and some were thrown away.
    pub(crate) has_missed: bool,
}

impl Heard {
    fn add(&mut self, text: String) {
        if self.texts.len() >= NOTIFICATIONS {
            self.texts.clear();
            self.has_missed = true;
        }
        self.texts.push_back(text);
    }
}

/// How work talks to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    /// In steps, which end with `sync`.
    Steps,
    /// With one message that has the whole text.
    Command,
}

/// What becomes of a connection after its use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum After {
    /// Others can use it.
    Fresh,
    /// A statement can have left something for the next user, which has to go first.
    Used,
    /// It has to be closed.
    Spent,
}

impl After {
    /// What it is after a statement that can leave something for the next user.
    pub(crate) fn used(&mut self) {
        *self = (*self).max(After::Used);
    }
}

/// Work that a connection does until its end. The connection knows how far it came.
pub(crate) trait Work: Send {
    /// What it gives.
    type Output: Send;

    /// Does the work.
    fn run(
        &mut self,
        connection: &mut Connection,
    ) -> impl Future<Output = Result<Self::Output, Trouble>> + Send;

    /// The text of its statement.
    fn text(&self) -> &str;

    /// The values of its statement, which no failure may show.
    fn values(&self) -> &[Value] {
        &[]
    }
}

/// A connection to the server.
pub(crate) struct Connection {
    stream: Stream,
    input: BytesMut,
    output: BytesMut,
    pub(crate) way: Arc<Way>,
    pub(crate) key: Key,
    /// Whether a transaction is open, as the server said last.
    pub(crate) status: Status,
    /// How far the work came that runs now.
    pub(crate) stage: Stage,
    pub(super) form: Form,
    /// The server only copies from another one, if it said so.
    pub(crate) is_standby: Option<bool>,
    /// The server begins transactions that only read, if it said so.
    pub(crate) only_reads: Option<bool>,
    pub(crate) after: After,
    pub(crate) opened: Moment,
    /// When it was used last.
    pub(crate) last: Moment,
    pub(crate) notified: Heard,
    /// Told when an answer is too large, so that the server can be told to stop.
    pub(crate) too_large: Arc<Notify>,
    /// The statements whose rows come in parts, by their numbers.
    pub(super) cursors: BTreeMap<u32, Cursor>,
    /// The one of them whose part has not ended yet.
    pub(super) unfinished: Option<u32>,
}

impl Connection {
    pub(crate) fn new(stream: Stream, way: Way) -> Connection {
        let now = Moment::now();
        Connection {
            stream,
            input: BytesMut::new(),
            output: BytesMut::new(),
            way: Arc::new(way),
            key: Key::default(),
            status: Status::Idle,
            stage: Stage::Asked,
            form: Form::Steps,
            is_standby: None,
            only_reads: None,
            after: After::Fresh,
            opened: now,
            last: now,
            notified: Heard::default(),
            too_large: Arc::new(Notify::new()),
            cursors: BTreeMap::new(),
            unfinished: None,
        }
    }

    /// Begins other work.
    pub(crate) fn start(&mut self) {
        self.stage = Stage::Asked;
        self.form = Form::Steps;
    }

    /// The bytes that are sent next.
    pub(crate) fn out(&mut self) -> &mut BytesMut {
        &mut self.output
    }

    /// Writes the steps of a statement.
    pub(super) fn statement(&mut self) -> Statement<'_> {
        Statement {
            out: &mut self.output,
        }
    }

    /// Sends what was written. The server can say something meanwhile, and stops reading if nobody
    /// takes it, so both ways are open.
    pub(crate) async fn send(&mut self) -> Result<(), Trouble> {
        let sent = poll_fn(|context| self.poll_send(context)).await;
        if self.output.capacity() > LARGE {
            self.output = BytesMut::new();
        }
        match sent {
            Ok(()) => Ok(()),
            // The server may have said why, before it closed the connection.
            Err(error) => Err(self.last_words(error.to_string()).await),
        }
    }

    fn poll_send(&mut self, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        while !self.output.is_empty() {
            match Pin::new(&mut self.stream).poll_write(context, &self.output) {
                Poll::Ready(Ok(0)) => return Poll::Ready(Err(cut())),
                Poll::Ready(Ok(count)) => self.output.advance(count),
                Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
                Poll::Pending => {
                    if self.input.len() > MOST_BYTES {
                        return Poll::Pending;
                    }
                    match self.poll_more(context) {
                        Poll::Ready(Ok(())) => {}
                        Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
                        Poll::Pending => return Poll::Pending,
                    }
                }
            }
        }
        Pin::new(&mut self.stream).poll_flush(context)
    }

    /// Reads some more bytes if there are any.
    fn poll_more(&mut self, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut piece = [0; 4096];
        let mut read = ReadBuf::new(&mut piece);
        match Pin::new(&mut self.stream).poll_read(context, &mut read) {
            Poll::Ready(Ok(())) if read.filled().is_empty() => Poll::Ready(Err(cut())),
            Poll::Ready(Ok(())) => {
                self.input.extend_from_slice(read.filled());
                Poll::Ready(Ok(()))
            }
            Poll::Ready(Err(error)) => Poll::Ready(Err(error)),
            Poll::Pending => Poll::Pending,
        }
    }

    /// The trouble of a connection that ended, with what the server said before.
    async fn last_words(&mut self, why: String) -> Trouble {
        let words = time::timeout(Duration::from_millis(100), async {
            loop {
                match wire::next(&mut self.input) {
                    Ok(Some(Incoming::Failed(error))) => return Some(error),
                    Ok(Some(_)) => {}
                    Ok(None) => match self.stream.read_buf(&mut self.input).await {
                        Ok(0) | Err(_) => return None,
                        Ok(_) => {}
                    },
                    Err(_) => return None,
                }
            }
        });
        Trouble::Gone(Gone {
            place: self.way.place.shown(),
            why,
            words: words.await.ok().flatten(),
        })
    }

    /// Waits for the next message that the work has to know.
    pub(crate) async fn next(&mut self) -> Result<Incoming, Trouble> {
        loop {
            if let Some(message) = self.take()? {
                return Ok(message);
            }
            if self.input.capacity() - self.input.len() < PIECE / 4 {
                self.input.reserve(PIECE);
            }
            match self.stream.read_buf(&mut self.input).await {
                Ok(0) => return Err(self.gone(CUT)),
                Ok(_) => {}
                Err(error) => return Err(self.gone(&error.to_string())),
            }
        }
    }

    /// Waits until another program has sent something. It can be stopped and called again.
    pub(crate) async fn wait_for_notified(&mut self) -> Result<(), Trouble> {
        loop {
            if self.take()?.is_some() {
                return Err(self.foreign());
            }
            if !self.notified.texts.is_empty() {
                return Ok(());
            }
            match self.stream.read_buf(&mut self.input).await {
                Ok(0) => return Err(self.gone(CUT)),
                Ok(_) => {}
                Err(error) => return Err(self.gone(&error.to_string())),
            }
        }
    }

    /// The next message that has come and that the work has to know. Notes the others.
    pub(super) fn take(&mut self) -> Result<Option<Incoming>, Trouble> {
        loop {
            let message = match wire::next(&mut self.input) {
                Ok(message) => message,
                Err(Unreadable::Foreign) => return Err(self.foreign()),
                Err(Unreadable::TooLarge) => return Err(Trouble::TooLarge(Kept::Unknown)),
            };
            match message {
                Some(Incoming::Nothing) => {}
                Some(Incoming::Setting { name, value }) => self.note(&name, &value),
                Some(Incoming::Notified(text)) => {
                    self.notified.add(text);
                }
                Some(Incoming::Failed(error)) if error.is_last => return Err(self.refused(error)),
                Some(Incoming::Ready(status)) => {
                    self.status = status;
                    return Ok(Some(Incoming::Ready(status)));
                }
                other => return Ok(other),
            }
        }
    }

    /// Notes a setting of the server that matters here.
    fn note(&mut self, name: &str, value: &str) {
        match name {
            "in_hot_standby" => self.is_standby = Some(value == "on"),
            "default_transaction_read_only" => self.only_reads = Some(value == "on"),
            _ => {}
        }
    }

    /// Whether the connection still works, as far as this machine knows. Asks nothing.
    pub(crate) fn is_open(&mut self) -> bool {
        let mut context = Context::from_waker(Waker::noop());
        loop {
            match self.poll_more(&mut context) {
                Poll::Pending => break,
                Poll::Ready(Ok(())) if self.input.len() <= LARGE => {}
                Poll::Ready(_) => return false,
            }
        }
        // Between two statements, the server only says how it is set.
        matches!(self.take(), Ok(None))
    }

    /// Says goodbye, if that is possible without waiting, and closes the connection.
    pub(crate) fn close(mut self) {
        frontend::terminate(&mut self.output);
        let mut context = Context::from_waker(Waker::noop());
        drop(self.poll_send(&mut context));
    }

    /// Gives memory back that only a large answer needed.
    pub(crate) fn shrink(&mut self) {
        if self.input.is_empty() && self.input.capacity() > LARGE {
            self.input = BytesMut::new();
        }
    }

    pub(crate) fn gone(&self, why: &str) -> Trouble {
        Trouble::Gone(Gone {
            place: self.way.place.shown(),
            why: why.to_owned(),
            words: None,
        })
    }

    /// The trouble of a connection that the server ends with these words.
    pub(crate) fn refused(&self, error: Box<ServerError>) -> Trouble {
        Trouble::Gone(Gone {
            place: self.way.place.shown(),
            why: CUT.to_owned(),
            words: Some(error),
        })
    }

    /// The trouble of an answer that no server of Postgres gives.
    pub(crate) fn foreign(&self) -> Trouble {
        self.gone("the answer is not one of the protocol of Postgres")
    }
}

/// Why a connection does not work any more, if nobody said more.
const CUT: &str = "the server closed the connection";

fn cut() -> io::Error {
    io::Error::new(io::ErrorKind::UnexpectedEof, CUT)
}
