//! Noticing a connection whose other side is gone without a word, and one that nobody uses.
//!
//! The system sees it first: what is sent to a machine that was switched off gets no answer of TCP. The
//! question of HTTP/2 is for what stands between, such as a proxy, which answers for itself.

use std::io;
use std::os::fd::AsFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use asterion_runtime_io::race;
use h2::{Ping, PingPong};
use socket2::{SockRef, TcpKeepalive};
use tokio::time;

/// How often a server asks whether a client is there.
pub(crate) const OF_A_SERVER: Duration = Duration::from_secs(60);

/// How often a client asks whether a server is there. Servers of others end the connection of a
/// client that asks more often than every five minutes while they send nothing.
pub(crate) const OF_A_CLIENT: Duration = Duration::from_secs(310);

/// How often it is looked at whether the connection has calls.
const LOOKING: Duration = Duration::from_secs(60);

/// How long the answer may take.
const ANSWERING: Duration = Duration::from_secs(20);

/// How long what was sent may be without an answer of TCP, and after which time without anything sent
/// the system asks for one. Without them, it notices a machine that is gone after a quarter of an hour.
const UNANSWERED: Duration = Duration::from_secs(20);
const SILENT: Duration = Duration::from_secs(60);

/// After how many looks without a call a connection is closed: five minutes.
const UNUSED: u32 = 5;

/// Has the system find out by itself whether the other side is there.
pub(crate) fn watch(stream: &impl AsFd) -> io::Result<()> {
    let socket = SockRef::from(stream);
    socket.set_tcp_keepalive(&TcpKeepalive::new().with_time(SILENT))?;
    socket.set_tcp_user_timeout(Some(UNANSWERED))
}

/// How many calls of a connection are open.
#[derive(Debug, Clone, Default)]
pub(crate) struct Open {
    count: Arc<AtomicUsize>,
    /// Whether a call ever came.
    is_used: Arc<AtomicBool>,
}

/// A call that is open until this is dropped.
#[derive(Debug)]
pub(crate) struct Busy(Arc<AtomicUsize>);

impl Open {
    pub(crate) fn another(&self) -> Busy {
        self.is_used.store(true, Ordering::Relaxed);
        self.count.fetch_add(1, Ordering::Relaxed);
        Busy(Arc::clone(&self.count))
    }

    pub(crate) fn count(&self) -> usize {
        self.count.load(Ordering::Relaxed)
    }

    /// Whether no call came so far.
    pub(crate) fn is_unused(&self) -> bool {
        !self.is_used.load(Ordering::Relaxed)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Why a connection should end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Over {
    /// The other side does not answer.
    Gone,
    /// It had no call for a while.
    Unused,
}

/// Ends when the connection of `pings` should end, whose other side is asked every `asking`.
pub(crate) async fn over(pings: Option<PingPong>, open: &Open, asking: Duration) -> Over {
    let gone = race::unless(gone(pings, asking), unused(open)).await;
    gone.map_or(Over::Unused, |()| Over::Gone)
}

/// Ends when the other side does not answer.
async fn gone(mut pings: Option<PingPong>, asking: Duration) {
    loop {
        time::sleep(asking).await;
        if let Some(pings) = &mut pings {
            let answer = time::timeout(ANSWERING, pings.ping(Ping::opaque())).await;
            if !matches!(answer, Ok(Ok(_))) {
                return;
            }
        }
    }
}

/// Ends when the connection had no call for a while.
async fn unused(open: &Open) {
    let mut looks = 0;
    while looks < UNUSED {
        time::sleep(LOOKING).await;
        looks = if open.count() == 0 { looks + 1 } else { 0 };
    }
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};

    use socket2::SockRef;

    use super::{SILENT, UNANSWERED, watch};

    // [PRG-238]
    #[test]
    fn the_system_finds_out_that_the_other_side_is_gone() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        watch(&stream).unwrap();
        let socket = SockRef::from(&stream);
        assert_eq!(socket.tcp_user_timeout().unwrap(), Some(UNANSWERED));
        assert!(socket.keepalive().unwrap());
        assert_eq!(socket.tcp_keepalive_time().unwrap(), SILENT);
    }
}
