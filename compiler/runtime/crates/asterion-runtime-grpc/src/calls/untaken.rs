//! Answers of a server that their clients do not take. A slow client is no mistake, so its call goes on for as long as
//! it wants. But a client that takes nothing keeps the place of its call among those that the server takes at once, and
//! a few of them could keep all places for ever. So when a call finds no place, the one ends whose client has taken
//! nothing for longest, if that is long enough.

use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;
use std::time::Duration;

use asterion_runtime_io::race::{self, Stopper};
use tokio::time::Instant;

/// How long a client may take nothing while others get no place: as long as one of HTTP.
const STUCK: Duration = Duration::from_secs(60);

/// The answers of a server that wait for their clients.
#[derive(Default)]
pub(crate) struct Untaken(Mutex<State>);

#[derive(Default)]
struct State {
    next: u64,
    /// By numbers that grow, so the first one waits for longest.
    waiting: BTreeMap<u64, Waits>,
}

struct Waits {
    since: Instant,
    ends: Stopper,
}

/// An answer that waits, until this is dropped.
struct Waiting<'untaken> {
    untaken: &'untaken Untaken,
    number: u64,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.untaken.state().waiting.remove(&self.number);
    }
}

impl Untaken {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for `room` for the next bytes of an answer. `None` if the call has to end for others.
    pub(crate) async fn room<T>(self: &Arc<Untaken>, room: impl Future<Output = T>) -> Option<T> {
        let mut room = pin!(room);
        // Most answers find room, and nobody has to know of them.
        let at_once = poll_fn(|context| Poll::Ready(room.as_mut().poll(context))).await;
        if let Poll::Ready(found) = at_once {
            return Some(found);
        }
        let (waiting, ends) = self.waits();
        let found = race::unless(room, ends).await;
        drop(waiting);
        found
    }

    fn waits(&self) -> (Waiting<'_>, impl Future<Output = ()> + Send + use<>) {
        let ends = Stopper::new();
        let stopped = ends.stopped();
        let mut state = self.state();
        let number = state.next;
        state.next += 1;
        let since = Instant::now();
        state.waiting.insert(number, Waits { since, ends });
        drop(state);
        let waiting = Waiting {
            untaken: self,
            number,
        };
        (waiting, stopped)
    }

    /// Ends the answer that has waited for longest, if its client had the time to take something.
    pub(crate) fn make_room(&self) {
        self.make_room_after(STUCK);
    }

    fn make_room_after(&self, stuck: Duration) {
        let mut state = self.state();
        if let Some(longest) = state.waiting.first_entry()
            && longest.get().since.elapsed() >= stuck
        {
            longest.remove().ends.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future;
    use std::sync::Arc;
    use std::time::Duration;

    use asterion_runtime_io::reactor;
    use tokio::time;

    use super::Untaken;

    // [PRG-75]
    #[test]
    fn the_answer_that_waits_for_longest_ends_for_a_call_without_a_place() {
        let untaken = Arc::new(Untaken::default());
        let wait = || {
            let untaken = Arc::clone(&untaken);
            reactor::tokio().spawn(async move { untaken.room(future::pending::<()>()).await })
        };
        reactor::tokio().block_on(async {
            assert_eq!(untaken.room(async { 7 }).await, Some(7));
            let first = wait();
            time::sleep(Duration::from_millis(60)).await;
            let second = wait();
            time::sleep(Duration::from_millis(20)).await;
            untaken.make_room();
            assert_eq!(untaken.state().waiting.len(), 2);
            untaken.make_room_after(Duration::from_millis(60));
            assert_eq!(first.await.unwrap(), None);
            // The other one had less time.
            untaken.make_room_after(Duration::from_millis(60));
            assert_eq!(untaken.state().waiting.len(), 1);
            second.abort();
            assert!(second.await.is_err());
            assert!(untaken.state().waiting.is_empty());
        });
    }
}
