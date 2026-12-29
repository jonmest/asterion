//! How a server ends when the system asks the program to stop (PRG-191, PRG-237), without a client that waits for
//! nothing: first it takes the connections that the system has for it already, and its address is free. Only then do its
//! connections hear of the end, and one that began or had an answer just now still has a moment for what its client sends
//! next: closed at once, it could end while a request is on its way, and a proxy sends no `POST` a second time.

use std::future::Future;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use tokio::net::{TcpListener, TcpStream};
use tokio::time;

use super::told;
use crate::race::Stopper;
use crate::reactor;

/// How long a connection may take for its next request, counted from its beginning or its last answer: the way there and
/// back, twice, for a client that is far away and speaks TLS. A proxy that has much to do sends the next one within this
/// time. Nobody hears of a wait that is so short.
const RECENT: Duration = Duration::from_millis(400);

/// How long every connection has for one. When the others of a proxy end after their answers, it takes those that it
/// did not use for long.
const LEAST: Duration = Duration::from_millis(100);

/// How often it is looked at whether a request came. A request that is in the system already is read meanwhile.
const LOOK: Duration = Duration::from_millis(5);

/// How many connections the system keeps for a listener at most, so that new ones cannot go on for ever.
const WAITING: usize = 1024;

/// How long the program waits for a server to let go of its address, which takes no time unless the machine stands still.
const LEAVING: Duration = Duration::from_secs(1);

/// The end of a server, in its order.
#[derive(Default)]
pub struct End {
    /// It takes no more connections.
    leaves: Stopper,
    /// It took its last ones, and its address is free.
    left: Stopper,
    /// Its connections take no more requests.
    asked: Stopper,
}

impl End {
    /// Ends when the server has to take its last connections.
    pub fn leaves(&self) -> impl Future<Output = ()> + Send + 'static {
        self.leaves.stopped()
    }

    /// Says that the address of the server is free.
    pub fn has_left(&self) {
        self.left.stop();
    }

    /// Whether the connections of the server should take no more requests.
    #[must_use]
    pub fn is_asked(&self) -> bool {
        self.asked.is_stopped()
    }

    /// Ends when a connection should take no more requests.
    pub fn asked(&self) -> impl Future<Output = ()> + Send + 'static {
        self.asked.stopped()
    }

    /// The same for a connection on which a request can still be on its way. `quiet` says how long nothing has come on
    /// it, and nothing if it need not wait for one. It has some time left if that is not long.
    pub async fn asked_on(&self, quiet: impl Fn() -> Option<Duration>) {
        self.asked().await;
        let asked = Instant::now();
        loop {
            time::sleep(LOOK).await;
            let is_long = |quiet| quiet >= RECENT && asked.elapsed() >= LEAST;
            if quiet().is_none_or(is_long) {
                return;
            }
        }
    }

    /// Ends a server that begins while the program ends.
    pub fn begin(&self) {
        self.leaves.stop();
        self.asked.stop();
    }
}

/// Has the servers take their last connections, and then tells the connections of all of them. Called on a thread that
/// runs no tasks.
pub fn ask(ends: &[&End]) {
    told::stopping();
    for end in ends {
        end.leaves.stop();
    }
    let left = async {
        for end in ends {
            end.left.stopped().await;
        }
    };
    let waited = reactor::tokio().block_on(async { time::timeout(LEAVING, left).await });
    drop(waited);
    for end in ends {
        end.asked.stop();
    }
}

/// A connection that the system took for a server.
#[derive(Debug)]
pub struct Taken {
    /// The connection.
    pub stream: TcpStream,
    /// The address of its other side.
    pub peer: SocketAddr,
}

/// Closes a listener, and gives back the connections that the system took for it and nobody has yet. Closed as they
/// are, they would be reset, and their clients could not know whether their requests were read. One whose beginning is
/// still on its way is reset, because it is no connection yet.
#[must_use]
pub fn last_connections(listener: TcpListener) -> Vec<Taken> {
    let mut found = Vec::new();
    // It does not wait: tokio made it so.
    let Ok(listener) = listener.into_std() else {
        return found;
    };
    while let (true, Ok((stream, peer))) = (found.len() < WAITING, listener.accept()) {
        let is_ready = stream.set_nonblocking(true);
        if let Ok(stream) = is_ready.and_then(|()| TcpStream::from_std(stream)) {
            found.push(Taken { stream, peer });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::ErrorKind;
    use std::net::TcpStream;
    use std::time::{Duration, Instant};

    use tokio::net::TcpListener;

    use super::{End, RECENT, ask, last_connections};
    use crate::reactor;

    // [PRG-191]
    #[test]
    fn a_listener_that_closes_gives_the_connections_that_wait() {
        let listener = reactor::tokio().block_on(TcpListener::bind("127.0.0.1:0"));
        let listener = listener.expect("a free port");
        let address = listener.local_addr().expect("an address");
        let clients: Vec<_> = (0..3).map(|_| TcpStream::connect(address)).collect();
        assert!(clients.iter().all(Result::is_ok));
        let _runtime = reactor::tokio().enter();
        assert_eq!(last_connections(listener).len(), 3);
        let after = TcpStream::connect(address).map_err(|error| error.kind());
        assert_eq!(after.err(), Some(ErrorKind::ConnectionRefused));
    }

    // [PRG-191]
    #[test]
    fn a_connection_is_told_at_once_unless_it_is_new_and_nothing_came() {
        let end = End::default();
        end.has_left();
        ask(&[&end]);
        let waited = |is_old: bool, looks: u32| {
            let start = Instant::now();
            let before = if is_old { RECENT } else { Duration::ZERO };
            let left = Cell::new(looks);
            let quiet = || {
                left.set(left.get().saturating_sub(1));
                (left.get() > 0).then(|| before + start.elapsed())
            };
            reactor::tokio().block_on(end.asked_on(quiet));
            start.elapsed()
        };
        assert!(waited(true, u32::MAX) < RECENT);
        assert!(waited(false, 3) < RECENT);
        assert!(waited(false, u32::MAX) >= RECENT);
        assert!(
            RECENT < Duration::from_millis(500),
            "nothing is said about it"
        );
    }
}
