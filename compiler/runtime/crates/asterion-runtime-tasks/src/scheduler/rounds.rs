//! The rounds in which a thread of Tokio runs what is ready. Each thread has a piece of work of Tokio for them.
//! It is woken when something comes into the line of the thread, and Tokio runs it there next, so nobody else is
//! woken for it.
//!
//! Tokio keeps what a thread woke last for that thread alone. In a round, that is never something that anybody
//! waits for: all that a task can wake goes into our lines, from which other threads can take it.

use std::cell::Cell as StdCell;
use std::future::{Future, poll_fn};
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use asterion_runtime_objects::reuse;
use tokio::task::{self, coop};

use super::queues::{self, Queue};
use super::threads::tokio;
use super::watcher;

/// After how many turns a round can end, so that connections and timers get theirs.
const TURNS: usize = 32;

/// How long a round lasts at least when more is ready. Many turns are over within a fraction of a microsecond, and
/// Tokio looks for other work after each round and wakes a thread for that.
const LASTS: Duration = Duration::from_micros(100);

thread_local! {
    /// Whether a round runs on this thread, which finds what comes into its line by itself.
    static RUNS: StdCell<bool> = const { StdCell::new(false) };
}

/// The work of Tokio that runs the rounds of one thread.
#[derive(Default)]
pub(super) struct Rounds {
    began: AtomicBool,
    waker: OnceLock<Waker>,
}

/// How many threads of Tokio have nothing to do now.
static PARKED: AtomicUsize = AtomicUsize::new(0);

/// Notes that a thread of Tokio has nothing to do.
pub(super) fn parks() {
    reuse::rests();
    PARKED.fetch_add(1, Ordering::SeqCst);
}

/// Notes that a thread of Tokio was woken.
pub(super) fn goes_on() {
    reuse::goes_on();
    PARKED.fetch_sub(1, Ordering::SeqCst);
}

/// Lets this thread, whose line is `queue`, run what is in it as soon as it has done what it does now.
pub(super) fn begin_here(queue: &'static Queue) {
    if RUNS.get() {
        return;
    }
    if let Some(waker) = queue.rounds.waker.get() {
        waker.wake_by_ref();
    } else if !queue.rounds.began.swap(true, Ordering::Relaxed) {
        drop(tokio().spawn(rounds_of(queue)));
    }
}

/// Whether a thread was called that has not come yet.
static CALLED: AtomicBool = AtomicBool::new(false);

/// Calls a thread for what is in the line for all, or in that of another thread.
pub(super) fn call_one() {
    if CALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    drop(tokio().spawn(async {
        CALLED.store(false, Ordering::SeqCst);
        until_nothing_is_ready().await;
    }));
    if RUNS.get() {
        let_another_come();
    }
}

/// Tokio keeps for this thread what it started last. This takes its place, so that another thread takes that.
fn let_another_come() {
    drop(tokio().spawn(async {}));
}

/// Calls another thread for what is in the line for all, because this one does nothing for a while.
pub(super) fn call_another() {
    call_one();
    let_another_come();
}

/// The same, if one has nothing to do.
pub(super) fn call_one_if_free() -> bool {
    let is_free = PARKED.load(Ordering::SeqCst) > 0;
    if is_free {
        call_one();
    }
    is_free
}

/// Starts work on Tokio itself, which takes a thread for itself. Only for work that nobody waits for: all other work
/// goes into the lines (`work.rs`).
pub(super) fn begin_beside_the_lines(work: impl Future<Output = ()> + Send + 'static) {
    drop(tokio().spawn(work));
}

async fn rounds_of(queue: &'static Queue) {
    loop {
        poll_fn(|context| {
            queue.rounds.waker.get_or_init(|| context.waker().clone());
            Poll::Ready(())
        })
        .await;
        // Another thread can have taken this over. It does not see what the first one would run next.
        let is_here = queues::own().is_some_and(|(_, own)| ptr::eq(own, queue));
        if !is_here && !queue.in_round.load(Ordering::SeqCst) {
            queues::give_away(queue);
        }
        until_nothing_is_ready().await;
        until_woken().await;
    }
}

/// Runs rounds, and lets Tokio look after connections and timers between them. Tokio does so before it goes on
/// with this, and wakes nobody for it.
async fn until_nothing_is_ready() {
    while round() == After::MoreIsReady {
        task::yield_now().await;
    }
}

async fn until_woken() {
    let mut waited = false;
    poll_fn(|_| {
        if waited {
            return Poll::Ready(());
        }
        waited = true;
        Poll::Pending
    })
    .await;
}

/// How a round ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    NothingIsReady,
    MoreIsReady,
}

/// Runs what is ready, one after the other.
fn round() -> After {
    let queue = queues::own().map(|(_, queue)| queue);
    watcher::begins(queue);
    RUNS.set(true);
    if queue.is_some_and(|queue| queue.waiting() > 1) {
        // Several came at once, as when several connections had something to read. One other thread is woken for
        // all of them. What comes during the round is mostly the next step of what runs now, and wakes nobody.
        call_one_if_free();
    }
    let mut after = After::MoreIsReady;
    let mut since = None;
    for turn in 1.. {
        // Tokio lets a piece of work read and write only so often before it has to give way.
        if !coop::has_budget_remaining() {
            break;
        }
        let Some(ready) = queues::next() else {
            after = After::NothingIsReady;
            break;
        };
        watcher::turn(queue);
        ready.run();
        watcher::turn(queue);
        // The clock is read only now and then, and not at all in a short round.
        if turn % TURNS == 0 && since.get_or_insert_with(Instant::now).elapsed() >= LASTS {
            break;
        }
    }
    RUNS.set(false);
    watcher::ends(queue);
    after
}
