//! Threads that rest until every other one is held up, because as many tasks calculate as there are threads. Then
//! the watcher calls one, and the short tasks of a server go on beside the long ones: Linux shares the cores
//! between all threads that want one.
//!
//! They are threads of Tokio, because only those can wait for connections and timers. One that rests waits inside
//! of a piece of work of Tokio, so it neither looks for work nor waits for connections. It has no line meanwhile,
//! and nothing lies in the place that Tokio keeps for it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use super::threads::number_of;
use super::{queues, rounds};

/// How many there are at least and at most. Between that, there are as many as other threads.
const FEWEST: usize = 2;
const MOST: usize = 8;

/// How long all threads are held up before a spare one is called. A thread that another program pushed from its core
/// looks the same, and is back sooner.
const HELD_UP: Duration = Duration::from_millis(10);

/// How long there are more threads than are needed before one goes to rest. So one that is called again and again
/// stays.
const NOT_NEEDED: Duration = Duration::from_millis(100);

/// How many were called and did not come yet.
static CALLED: Mutex<usize> = Mutex::new(0);
static COMES: Condvar = Condvar::new();

/// Tells one that it is not needed any more.
static GOES: Notify = Notify::const_new();

/// How many rest.
static RESTING: AtomicUsize = AtomicUsize::new(0);

/// How many spare threads there are beside `workers` others, or as many as `ASTERION_SPARE_THREADS` says. A debugger
/// says that there are none: it runs all tasks on one thread, so that a step goes on with the task that it is in, and a
/// thread that it stopped looks as if it was held up.
pub(super) fn beside(workers: usize) -> usize {
    let asked = number_of("ASTERION_SPARE_THREADS");
    asked.unwrap_or_else(|| workers.clamp(FEWEST, MOST))
}

/// Lets `count` threads rest.
pub(super) fn start(count: usize) {
    for _ in 0..count {
        rounds::begin_beside_the_lines(async {
            loop {
                rest();
                // The thread is one like all others now. Whichever takes this up again goes to rest.
                GOES.notified().await;
            }
        });
    }
}

/// Rests on this thread until one is called.
fn rest() {
    let queue = queues::own().map(|(_, queue)| queue);
    if let Some(queue) = queue {
        queue.rests.store(true, Ordering::SeqCst);
        queues::give_away(queue);
    }
    if queues::FOR_ALL.waiting() > 0 {
        // This thread may have been the one that was about to run it.
        rounds::call_another();
    }
    RESTING.fetch_add(1, Ordering::SeqCst);
    let mut called = CALLED.lock().unwrap_or_else(PoisonError::into_inner);
    while *called == 0 {
        called = COMES.wait(called).unwrap_or_else(PoisonError::into_inner);
    }
    *called -= 1;
    drop(called);
    RESTING.fetch_sub(1, Ordering::SeqCst);
    if let Some(queue) = queue {
        queue.rests.store(false, Ordering::SeqCst);
    }
}

/// How many threads do not rest, and how many of them are at the same task as at the last look.
#[derive(Clone, Copy, Default)]
pub(super) struct Threads {
    pub(super) active: usize,
    pub(super) held: usize,
}

/// What the watcher knows of the spare threads.
pub(super) struct Spares {
    /// How many threads there are without them.
    workers: usize,
    /// Since when all are held up.
    held_up: Option<Instant>,
    /// Since when there is one too many.
    not_needed: Option<Instant>,
}

impl Spares {
    pub(super) fn new(workers: usize) -> Spares {
        Spares {
            workers,
            held_up: None,
            not_needed: None,
        }
    }

    /// Calls a spare thread, or sends one to rest, after what a look at all threads found.
    pub(super) fn after_look(&mut self, seen: Threads) {
        let Threads { active, held } = seen;
        let calls = held == active && active > 0 && RESTING.load(Ordering::SeqCst) > 0;
        if lasts(&mut self.held_up, calls.then_some(HELD_UP)) {
            *CALLED.lock().unwrap_or_else(PoisonError::into_inner) += 1;
            COMES.notify_one();
        }
        // One beside those that are held up is still needed.
        let is_enough = active > self.workers && active > self.workers + held;
        if lasts(&mut self.not_needed, is_enough.then_some(NOT_NEEDED)) {
            GOES.notify_one();
        }
    }
}

/// Whether something is so since the look at `since`, for as long as `time` says. Then it begins anew. No time means
/// that it is not so now.
fn lasts(since: &mut Option<Instant>, time: Option<Duration>) -> bool {
    let Some(time) = time else {
        *since = None;
        return false;
    };
    let lasted = since.get_or_insert_with(Instant::now).elapsed() >= time;
    if lasted {
        *since = None;
    }
    lasted
}
