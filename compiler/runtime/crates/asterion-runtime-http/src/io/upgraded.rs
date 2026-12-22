//! Connections that go on in another protocol after the answer 101, such as those of web sockets (PRG-63). The
//! writer of the answer, or of the request of the client, then writes to the connection itself, and
//! the body of the other side is what comes from it, until either side ends it.

use std::future::{Future, poll_fn};
use std::io;
use std::pin::{Pin, pin};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};

use asterion_runtime_io::race;
use hyper::body::Bytes;
use hyper::rt::{self, Read, Write};
use hyper::upgrade::{OnUpgrade, Upgraded};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf, split};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// How many bytes are read from the connection at once.
const BUFFER: usize = 16 * 1024;

/// What comes from a connection. One part waits at most, so a program that reads slowly slows the
/// other side.
pub(crate) type Came = mpsc::Receiver<Bytes>;

/// A connection that hyper gave back, as Tokio reads and writes it.
struct Connection(Upgraded);

impl AsyncRead for Connection {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let mut inner = rt::ReadBuf::new(buffer.initialize_unfilled());
        let polled = Pin::new(&mut self.get_mut().0).poll_read(context, inner.unfilled());
        let count = inner.filled().len();
        buffer.advance(count);
        polled
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().0).poll_write(context, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().0).poll_shutdown(context)
    }
}

/// The work that carries `parts` to the connection, and what comes from it to the receiver. It ends
/// when both directions have: the writer ended or broke off, and the other side did, or nobody
/// reads anymore.
pub(crate) fn carry(
    upgrade: OnUpgrade,
    parts: mpsc::Receiver<Bytes>,
) -> (impl Future<Output = ()> + Send + 'static, Came) {
    let (sender, came) = mpsc::channel(1);
    let work = async move {
        let Ok(upgraded) = upgrade.await else {
            return;
        };
        let (reading, writing) = split(Connection(upgraded));
        both(read(reading, sender), write(writing, parts)).await;
    };
    (work, came)
}

/// Gives what comes from the connection to the program, until it ends or nobody reads anymore.
async fn read(mut from: impl AsyncRead + Unpin, sender: mpsc::Sender<Bytes>) {
    let mut buffer = vec![0; BUFFER];
    let work = async {
        while let Ok(count) = from.read(&mut buffer).await {
            let bytes = Bytes::copy_from_slice(buffer.get(..count).unwrap_or(&[]));
            if bytes.is_empty() || sender.send(bytes).await.is_err() {
                return;
            }
        }
    };
    race::unless(work, sender.closed()).await;
}

/// Writes the parts of the program to the connection, and then says that no more come.
async fn write(mut to: impl AsyncWrite + Unpin, mut parts: mpsc::Receiver<Bytes>) {
    while let Some(part) = parts.recv().await {
        if to.write_all(&part).await.is_err() || to.flush().await.is_err() {
            return;
        }
    }
    drop(to.shutdown().await);
}

/// Runs two works at once, until both have ended.
async fn both(first: impl Future<Output = ()>, second: impl Future<Output = ()>) {
    let mut first = pin!(first);
    let mut second = pin!(second);
    let mut done = (false, false);
    poll_fn(|context| {
        done.0 = done.0 || first.as_mut().poll(context).is_ready();
        done.1 = done.1 || second.as_mut().poll(context).is_ready();
        if done == (true, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

/// What came from an upgraded connection of the client, on its way inside of the answer 101.
#[derive(Clone)]
pub(crate) struct Carried(Arc<Mutex<Option<Came>>>);

impl Carried {
    /// Puts what comes into an answer.
    pub(crate) fn new(came: Came) -> Carried {
        Carried(Arc::new(Mutex::new(Some(came))))
    }

    /// Takes it out again, once.
    pub(crate) fn take(&self) -> Option<Came> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The work of the upgraded connection of a client of a server, if there is one. It counts as the
/// connection, so that the server has no more open than it may, and stops them with itself.
#[derive(Default)]
pub(crate) struct Running(Mutex<Option<JoinHandle<()>>>);

impl Running {
    /// Notes the work.
    pub(crate) fn set(&self, work: JoinHandle<()>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(work);
    }

    /// Waits until the work has ended. Dropping this wait ends the work.
    pub(crate) async fn ended(&self) {
        let work = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(work) = work {
            let mut work = Ending(work);
            drop(Pin::new(&mut work.0).await);
        }
    }
}

/// A work that ends when nobody waits for it anymore.
struct Ending(JoinHandle<()>);

impl Drop for Ending {
    fn drop(&mut self) {
        self.0.abort();
    }
}
