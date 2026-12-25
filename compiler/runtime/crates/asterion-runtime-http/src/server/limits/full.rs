//! What a server says when it takes no more connections, so that whoever looks at night knows why people
//! wait although the program does nothing wrong.

use std::io;
use std::os::fd::AsRawFd;
use std::sync::Arc;
use std::time::{Duration, Instant};

use asterion_runtime_panics::console;
use tokio::net::TcpListener;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time;

use super::super::ending::finishing::{Crowd, Finishing};

/// How long the same is not said again.
const QUIET: Duration = Duration::from_secs(60);

/// How often a full server looks whether somebody waits for a place.
const LOOK: Duration = Duration::from_millis(50);

/// The places of a server for connections.
pub(crate) struct Places {
    free: Arc<Semaphore>,
    most: usize,
    address: String,
    full: Full,
}

impl Places {
    pub(crate) fn new(most: usize, address: &str) -> Places {
        let most = most.clamp(1, Semaphore::MAX_PERMITS);
        Places {
            free: Arc::new(Semaphore::new(most)),
            most,
            address: address.to_owned(),
            full: Full::default(),
        }
    }

    /// Waits for a place. While somebody waits at `listener` for one, the answers of the server ask their
    /// clients to close the connection, so that no place is kept for somebody who asks for nothing.
    pub(crate) async fn next(
        &mut self,
        listener: &TcpListener,
        finishing: &Finishing,
    ) -> Option<OwnedSemaphorePermit> {
        loop {
            let place = Arc::clone(&self.free).acquire_owned();
            if self.free.available_permits() == 0 {
                let crowd = crowd_at(listener);
                finishing.crowd(crowd);
                if crowd == Crowd::Waits {
                    self.full.reached(&self.address, self.most);
                }
            }
            if let Ok(place) = time::timeout(LOOK, place).await {
                finishing.crowd(Crowd::Nobody);
                return place.ok();
            }
        }
    }

    /// Waits for a place for one of the last connections.
    pub(crate) async fn last(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.free).acquire_owned().await.ok()
    }

    pub(crate) fn refused(&mut self, error: &io::Error) {
        self.full.refused(&self.address, error);
    }
}

/// Whether a connection waits to be taken.
fn crowd_at(listener: &TcpListener) -> Crowd {
    let mut asked = libc::pollfd {
        fd: listener.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `asked` is one entry that the system may write, and the listener is open. It does not wait.
    let found = unsafe { libc::poll(&raw mut asked, 1, 0) };
    if found > 0 {
        Crowd::Waits
    } else {
        Crowd::Nobody
    }
}

/// Says the reasons of one server, each at most once in a minute.
#[derive(Debug, Default)]
struct Full {
    most: Option<Instant>,
    system: Option<Instant>,
}

impl Full {
    /// As many connections are open as `most` says.
    fn reached(&mut self, address: &str, most: usize) {
        if is_due(&mut self.most, Instant::now()) {
            say(&format!(
                "{address}: {most} connections are open, which is `most` of the server, and others wait until \
                 one closes"
            ));
        }
    }

    /// The system gave no connection. A client that left before it was taken is nothing to say.
    fn refused(&mut self, address: &str, error: &io::Error) {
        let is_ours = matches!(
            error.raw_os_error(),
            Some(libc::EMFILE | libc::ENFILE | libc::ENOBUFS | libc::ENOMEM)
        );
        if is_ours && is_due(&mut self.system, Instant::now()) {
            say(&format!(
                "{address}: the system gives the program no more connections, and others wait: {error}"
            ));
        }
    }
}

/// Whether something can be said again at `now`, which is then the last time that it was.
fn is_due(last: &mut Option<Instant>, now: Instant) -> bool {
    let is_due = last.is_none_or(|last| now.saturating_duration_since(last) >= QUIET);
    if is_due {
        *last = Some(now);
    }
    is_due
}

fn say(text: &str) {
    console::print_error_line(format!("warning: {text}").as_bytes());
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    // [PRG-182]
    #[test]
    fn the_same_is_said_once_in_a_minute() {
        let start = Instant::now();
        let mut last = None;
        let said = [0, 1, 59, 60, 61, 125]
            .map(|seconds| super::is_due(&mut last, start + Duration::from_secs(seconds)));
        assert_eq!(said, [true, false, false, true, false, true]);
    }
}
