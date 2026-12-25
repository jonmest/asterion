//! What a server knows of each connection that is open: whether a request runs on it, and since when none does.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use crate::race::Stopper;

/// How long a connection may say nothing at all while others wait. That is time for the greeting of TLS from far away.
const SILENT: Duration = Duration::from_secs(5);

/// The connections of a server.
#[derive(Default)]
pub(super) struct Seats {
    open: Mutex<Open>,
    is_crowded: AtomicBool,
}

/// Those that are open, by their number.
#[derive(Default)]
struct Open {
    next: u64,
    seats: BTreeMap<u64, Arc<Seat>>,
}

/// Whether somebody waits for a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Crowd {
    Nobody,
    Waits,
}

/// A connection of a server.
pub struct Seat {
    number: u64,
    uses: Mutex<Uses>,
    leaves: Stopper,
    seats: Weak<Seats>,
}

/// What happens on a connection.
struct Uses {
    /// How many requests are open.
    open: usize,
    /// When the last one ended, or the connection began.
    since: Instant,
    said: Said,
}

/// What came on a connection last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Said {
    Nothing,
    /// The first bytes of its first request.
    First,
    /// A whole request.
    Request,
    /// The first bytes of another one.
    Another,
}

/// A request that is open until this is dropped.
pub struct Busy(Option<Arc<Seat>>);

/// A connection that was idle.
pub(super) struct Idle {
    seat: Arc<Seat>,
    since: Instant,
}

impl Seats {
    pub(super) fn another(self: &Arc<Seats>) -> Arc<Seat> {
        let mut open = self.open();
        let number = open.next;
        open.next = number.wrapping_add(1);
        let seat = Arc::new(Seat::new(number, Arc::downgrade(self)));
        open.seats.insert(number, Arc::clone(&seat));
        seat
    }

    /// Says whether somebody waits for a place.
    pub(super) fn crowd(&self, crowd: Crowd) {
        self.is_crowded
            .store(crowd == Crowd::Waits, Ordering::Relaxed);
    }

    /// The connections that can end, and the one that has been idle for longest at the end.
    pub(super) fn idle(&self) -> Vec<Idle> {
        let open = self.open();
        let idle = open.seats.values().filter_map(|seat| {
            let since = seat.idle_since()?;
            let seat = Arc::clone(seat);
            Some(Idle { seat, since })
        });
        let mut idle: Vec<Idle> = idle.collect();
        drop(open);
        idle.sort_by_key(|idle| Reverse(idle.since));
        idle
    }

    fn open(&self) -> MutexGuard<'_, Open> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Idle {
    /// Asks the connection to end, if it had no request since then, and says whether that is so.
    pub(super) fn ends(&self) -> bool {
        let is_idle = self.seat.idle_since() == Some(self.since);
        if is_idle {
            self.seat.leaves.stop();
        }
        is_idle
    }
}

impl Seat {
    fn new(number: u64, seats: Weak<Seats>) -> Seat {
        Seat {
            number,
            uses: Mutex::new(Uses {
                open: 0,
                since: Instant::now(),
                said: Said::Nothing,
            }),
            leaves: Stopper::new(),
            seats,
        }
    }

    /// That of a connection that has no place at a server, such as one of a client.
    #[must_use]
    pub fn alone() -> Arc<Seat> {
        Arc::new(Seat::new(0, Weak::new()))
    }

    fn uses(&self) -> MutexGuard<'_, Uses> {
        self.uses.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Since when it has no request, if it can end for somebody who waits.
    fn idle_since(&self) -> Option<Instant> {
        if self.leaves.is_stopped() {
            return None;
        }
        let uses = self.uses();
        let can_end = match uses.said {
            Said::Nothing => uses.since.elapsed() >= SILENT,
            Said::Request => uses.open == 0,
            Said::First | Said::Another => false,
        };
        can_end.then_some(uses.since)
    }

    /// Ends when the connection should end, because others wait for its place.
    pub fn leaves(&self) -> impl Future<Output = ()> + Send + 'static {
        self.leaves.stopped()
    }

    /// Whether somebody waits for a place, so that no connection is kept after its answer.
    #[must_use]
    pub fn is_crowded(&self) -> bool {
        let seats = self.seats.upgrade();
        seats.is_some_and(|seats| seats.is_crowded.load(Ordering::Relaxed))
    }

    /// Notes that a request begins, until the result is dropped.
    #[must_use]
    pub fn another(self: &Arc<Seat>) -> Busy {
        let mut uses = self.uses();
        uses.open += 1;
        uses.said = Said::Request;
        drop(uses);
        Busy(Some(Arc::clone(self)))
    }

    /// Notes that the first bytes of a request came.
    pub fn begins(&self) {
        let mut uses = self.uses();
        uses.said = match uses.said {
            Said::Nothing | Said::First => Said::First,
            Said::Request | Said::Another => Said::Another,
        };
    }

    /// How many requests are open.
    #[must_use]
    pub fn count(&self) -> usize {
        self.uses().open
    }

    /// Whether a request is open.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.count() > 0
    }

    /// Whether no request came yet.
    #[must_use]
    pub fn is_unused(&self) -> bool {
        matches!(self.uses().said, Said::Nothing | Said::First)
    }

    /// Whether nothing of a request came yet.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.uses().said == Said::Nothing
    }

    /// How long it has had no request, which is nothing while one is open.
    #[must_use]
    pub fn idle(&self) -> Duration {
        let uses = self.uses();
        if uses.open == 0 {
            uses.since.elapsed()
        } else {
            Duration::ZERO
        }
    }

    /// Its connection is closed.
    pub(super) fn closed(&self) {
        if let Some(seats) = self.seats.upgrade() {
            seats.open().seats.remove(&self.number);
        }
    }
}

impl Busy {
    /// The request never ends, because its connection goes on in another protocol.
    pub fn stay(&mut self) {
        self.0 = None;
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(seat) = &self.0 {
            let mut uses = seat.uses();
            uses.open = uses.open.saturating_sub(1);
            uses.since = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use super::Seats;

    // [PRG-183]
    #[test]
    fn the_longest_idle_ends_first_and_none_with_a_request() {
        let seats = Arc::new(Seats::default());
        let all = [0, 1, 2, 3, 4].map(|_| seats.another());
        let [late, early, busy, begun, silent] = &all;
        let _runs = busy.another();
        drop(begun.another());
        begun.begins();
        drop(early.another());
        thread::sleep(Duration::from_millis(5));
        drop(late.another());
        let mut idle = seats.idle();
        // The one that said nothing so far is new.
        assert_eq!(idle.len(), 2);
        let first = idle.pop().unwrap();
        assert!(first.ends() && !first.ends());
        assert!(early.leaves.is_stopped() && !silent.leaves.is_stopped());
        // The other one got a request in the meantime.
        drop(late.another());
        assert!(!idle.pop().unwrap().ends() && !late.leaves.is_stopped());
    }
}
