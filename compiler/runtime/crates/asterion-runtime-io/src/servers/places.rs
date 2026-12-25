//! The places of a server for connections. While all are taken and somebody waits, the server closes the
//! connections that nobody needs: those without a request, the one that has been idle for longest first, and
//! those that never said anything. It says so, so that whoever looks at night knows why people wait.

use std::io;
use std::os::fd::AsRawFd;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time;

use super::full::Full;
pub use super::seats::{Busy, Seat};
use super::seats::{Crowd, Idle, Seats};

/// How often a full server looks whether somebody waits for a place.
const LOOK: Duration = Duration::from_millis(50);

/// The places of a server.
pub struct Places {
    free: Arc<Semaphore>,
    most: usize,
    address: String,
    seats: Arc<Seats>,
    /// Those that were idle when it was looked last, and the one that was so for longest at the end.
    idle: Vec<Idle>,
    full: Full,
}

/// The place of a connection, until this is dropped.
pub struct Place {
    seat: Arc<Seat>,
    _permit: OwnedSemaphorePermit,
}

impl Place {
    /// What the connection notes of its requests.
    #[must_use]
    pub fn seat(&self) -> Arc<Seat> {
        Arc::clone(&self.seat)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.seat.closed();
    }
}

impl Places {
    /// `most` places, or the most that there can be, for the server at `address`.
    #[must_use]
    pub fn new(most: usize, address: &str) -> Places {
        let most = most.clamp(1, Semaphore::MAX_PERMITS);
        Places {
            free: Arc::new(Semaphore::new(most)),
            most,
            address: address.to_owned(),
            seats: Arc::default(),
            idle: Vec::new(),
            full: Full::default(),
        }
    }

    /// Waits for a place. While somebody waits at `listener` for one, connections without a request are closed.
    pub async fn next(&mut self, listener: &TcpListener) -> Option<OwnedSemaphorePermit> {
        loop {
            if self.free.available_permits() == 0 {
                let crowd = crowd_at(listener);
                self.seats.crowd(crowd);
                if crowd == Crowd::Waits {
                    self.full.reached(&self.address, self.most);
                    self.make_room();
                }
            }
            let place = Arc::clone(&self.free).acquire_owned();
            if let Ok(place) = time::timeout(LOOK, place).await {
                self.seats.crowd(Crowd::Nobody);
                return place.ok();
            }
        }
    }

    /// Waits for a place for one of the last connections.
    pub async fn last(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.free).acquire_owned().await.ok()
    }

    /// Gives a place to a connection that begins now.
    #[must_use]
    pub fn taken(&self, permit: OwnedSemaphorePermit) -> Place {
        Place {
            seat: self.seats.another(),
            _permit: permit,
        }
    }

    /// The system gave no connection.
    pub fn refused(&mut self, error: &io::Error) {
        self.full.refused(&self.address, error);
    }

    /// Asks the connection that has been idle for longest to end. All are only looked at when none is left of
    /// those that were idle the last time, so that this is quick also with many who wait.
    fn make_room(&mut self) {
        let mut is_new = false;
        loop {
            while let Some(idle) = self.idle.pop() {
                if idle.ends() {
                    return;
                }
            }
            if is_new {
                return;
            }
            self.idle = self.seats.idle();
            is_new = true;
        }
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
