//! Connections: opening, reading, writing, and closing them.

use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Waker};
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::bytes;
use asterion_runtime_values::{text, values};
#[cfg(feature = "tls")]
use tokio::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex as Lock;
use tokio::time;

use super::names;
use super::problems::{self, NetProblem};
use crate::addresses;
use crate::handles::{self, Handle};
use crate::race::{self, Stopper};
use crate::reactor::{self, Work};
use crate::results;
#[cfg(feature = "tls")]
use crate::tls;

/// The most that one read of the system takes.
const PART: usize = 65536;

/// The two directions of a connection, with TLS or without it.
struct Halves {
    reader: Box<dyn AsyncRead + Send + Unpin>,
    writer: Box<dyn AsyncWrite + Send + Unpin>,
}

/// A connection that is open.
pub(super) struct Connection {
    peer: String,
    reader: Lock<Box<dyn AsyncRead + Send + Unpin>>,
    writer: Lock<Box<dyn AsyncWrite + Send + Unpin>>,
    /// The connection was lost: reading fails from then on.
    lost: AtomicBool,
    closed: Stopper,
}

impl Drop for Connection {
    /// Says good-bye, which TLS asks for: without it, the other side cannot tell the end from a connection that
    /// somebody cut. It waits for nobody, so a side that takes nothing any more does not hear it.
    fn drop(&mut self) {
        let writer = Pin::new(self.writer.get_mut());
        let _is_said = writer.poll_shutdown(&mut Context::from_waker(Waker::noop()));
    }
}

/// The connections that are open, by their number.
static OPEN: Mutex<BTreeMap<u64, Arc<Connection>>> = Mutex::new(BTreeMap::new());

/// Keeps a stream as an open connection, and gives back its `Open`.
pub(super) fn opened(stream: TcpStream) -> u64 {
    drop(stream.set_nodelay(true));
    let peer = peer(&stream);
    kept(&peer, plain(stream))
}

/// The address of the other side.
fn peer(stream: &TcpStream) -> String {
    stream
        .peer_addr()
        .map_or_else(|_| "unknown".to_owned(), addresses::text)
}

/// Keeps both directions as an open connection, and gives back its `Open`.
fn kept(peer: &str, halves: Halves) -> u64 {
    let connection = Connection {
        peer: peer.to_owned(),
        reader: Lock::new(halves.reader),
        writer: Lock::new(halves.writer),
        lost: AtomicBool::new(false),
        closed: Stopper::new(),
    };
    let number = handles::number(Handle::Connection);
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.insert(number, Arc::new(connection));
    let held = handles::held(Handle::Connection, number);
    values::fields(0, &[number, text::new(peer), held], 0b110)
}

/// The failure for the use of a connection that was closed. Another task can have closed it, so it is no panic.
fn closed(connection: u64) -> Pair {
    let peer = text::string(objects::field(connection, 1));
    results::answer(reactor::Waited::Done(()), |()| {
        NetProblem::Closed.failure(&peer)
    })
}

/// The open connection of an `Open`, or `None` for one that was closed.
fn connection_of(connection: u64) -> Option<Arc<Connection>> {
    let number = objects::field(connection, 0);
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.get(&number).map(Arc::clone)
}

/// Opens a connection to `address`, and makes the two directions of it with `encrypt`, all of it in at most
/// `millis` milliseconds.
fn connect_with<Encrypting>(
    address: u64,
    millis: u64,
    encrypt: impl FnOnce(String, TcpStream) -> Encrypting + Send + 'static,
) -> Pair
where
    Encrypting: Future<Output = Result<Halves, NetProblem>> + Send,
{
    let address = text::string(address);
    let Some(parsed) = addresses::parse(&address) else {
        return results::answer(reactor::Waited::Done(()), |()| {
            NetProblem::BadAddress.failure(&address)
        });
    };
    let target = address.clone();
    let connecting = async move {
        let found = names::look_up(&parsed.host, parsed.port).await;
        let connected = TcpStream::connect(&*found.map_err(problems::of_name)?).await;
        let stream = connected.map_err(|error| problems::of(&error, "connect", &target))?;
        drop(stream.set_nodelay(true));
        let peer = peer(&stream);
        Ok((peer, encrypt(parsed.host, stream).await?))
    };
    let waited = reactor::wait(Work::Connection, async move {
        let connected = time::timeout(Duration::from_millis(millis), connecting).await;
        connected.unwrap_or(Err(NetProblem::TimedOut))
    });
    results::answer(waited, |connected: Result<_, NetProblem>| match connected {
        Ok((peer, halves)) => results::ok_object(kept(&peer, halves)),
        Err(problem) => problem.failure(&address),
    })
}

/// The two directions of a connection without TLS.
fn plain(stream: TcpStream) -> Halves {
    let (reader, writer) = stream.into_split();
    Halves {
        reader: Box::new(reader),
        writer: Box::new(writer),
    }
}

/// `Tcp.open_plain(address, millis)`.
#[must_use]
pub fn connect(address: u64, millis: u64) -> Pair {
    connect_with(address, millis, |_, stream| ready(Ok(plain(stream))))
}

/// `Tcp.open_tls(address, millis)`.
#[cfg(feature = "tls")]
#[must_use]
pub fn connect_tls(address: u64, millis: u64) -> Pair {
    connect_with(address, millis, |host, stream| async move {
        let encrypted = tls::connect(&host, stream).await;
        let encrypted = encrypted.map_err(|problem| NetProblem::Other(problem.0))?;
        let (reader, writer) = io::split(encrypted);
        Ok(Halves {
            reader: Box::new(reader),
            writer: Box::new(writer),
        })
    })
}

/// `Tcp.open_tls(address, millis)` of a start program without TLS, which `asterion` gives to no program
/// that calls this.
#[cfg(not(feature = "tls"))]
#[must_use]
pub fn connect_tls(address: u64, millis: u64) -> Pair {
    connect_with(address, millis, |_, _| {
        let missing = "this start program has no TLS".to_owned();
        ready(Err(NetProblem::Other(missing)))
    })
}

/// `tcp.read(connection, count)`: at most `count` bytes, and none at the end.
#[must_use]
pub fn read(connection: u64, count: u64) -> Pair {
    let Some(found) = connection_of(connection) else {
        return closed(connection);
    };
    let peer = found.peer.clone();
    if count == 0 {
        return results::answer(reactor::Waited::Done(()), |()| {
            results::ok_object(bytes::array(&[]))
        });
    }
    let count = usize::try_from(count).unwrap_or(PART).min(PART);
    let waited = reactor::wait(Work::Connection, async move {
        let stopped = found.closed.stopped();
        let reading = async {
            if found.lost.load(Ordering::Relaxed) {
                return Err(NetProblem::Closed);
            }
            let mut reader = found.reader.lock().await;
            let mut part = vec![0; count];
            match reader.read(&mut part).await {
                // The other side ended its sending, and can still wait for an answer.
                Ok(0) => Ok(Vec::new()),
                Ok(read) => {
                    part.truncate(read);
                    Ok(part)
                }
                Err(_) => {
                    found.lost.store(true, Ordering::Relaxed);
                    Err(NetProblem::Closed)
                }
            }
        };
        race::unless(reading, stopped)
            .await
            .unwrap_or(Err(NetProblem::Closed))
    });
    results::answer(waited, |read| match read {
        Ok(bytes) => results::ok_object(bytes::array(&bytes)),
        Err(problem) => problem.failure(&peer),
    })
}

/// `tcp.write(connection, bytes)`: writes all bytes.
#[must_use]
pub fn write(connection: u64, bytes: u64) -> Pair {
    let Some(found) = connection_of(connection) else {
        return closed(connection);
    };
    let peer = found.peer.clone();
    let bytes = bytes::to_vec(bytes);
    let waited = reactor::wait(Work::Connection, async move {
        if found.lost.load(Ordering::Relaxed) {
            return Err(NetProblem::Closed);
        }
        if bytes.is_empty() {
            return Ok(());
        }
        let stopped = found.closed.stopped();
        let writing = async {
            let mut writer = found.writer.lock().await;
            let written = match writer.write_all(&bytes).await {
                // TLS keeps the last part until then.
                Ok(()) => writer.flush().await,
                Err(error) => Err(error),
            };
            written.map_err(|_| {
                found.lost.store(true, Ordering::Relaxed);
                NetProblem::Closed
            })
        };
        race::unless(writing, stopped)
            .await
            .unwrap_or(Err(NetProblem::Closed))
    });
    results::answer(waited, |written| match written {
        Ok(()) => results::ok_number(0),
        Err(problem) => problem.failure(&peer),
    })
}

/// `Tcp.close_open(open)`. Closing a connection again does nothing.
#[must_use]
pub fn close(connection: u64) -> Pair {
    remove(objects::field(connection, 0));
    results::unit()
}

/// Closes the connection with a number if it is open, when the last reference to its `Connection`
/// went.
pub fn unused(number: u64) {
    remove(number);
}

/// Closes the connection with a number, if it is open.
fn remove(number: u64) {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    if let Some(found) = removed {
        found.closed.stop();
    }
}
