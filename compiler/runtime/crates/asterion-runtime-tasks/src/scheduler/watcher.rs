//! The one thread that watches all others. A thread that runs a task for long is noticed here: what waits in its
//! line goes to the line for all, and one other thread is woken for it. That one also waits for connections and
//! timers from then on, which nobody does if the thread that did so is held up. So a thread is woken only when it
//! is needed, and not for each task that becomes ready.
//!
//! It looks every 50 microseconds at first, and less often while all goes well. It sleeps when there was nothing to
//! do for a while.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Builder, Thread};
use std::time::Duration;

use asterion_runtime_panics::failure;

use super::queues::{self, FOR_ALL, Queue, queues};
use super::rounds;
use super::spares::{self, Spares, Threads};

/// How long it pauses between two looks: at first, and at most.
const SHORT: Duration = Duration::from_micros(50);
const LONG: Duration = Duration::from_millis(1);

/// After how many looks that found nothing the pauses get longer.
const UNTIL_LONGER: u32 = 20;

/// After how many looks at threads that all have nothing to do it sleeps.
const UNTIL_ASLEEP: u32 = 40;

/// Whether it sleeps, and has to be woken when a round begins.
static ASLEEP: AtomicBool = AtomicBool::new(false);
static THREAD: OnceLock<Thread> = OnceLock::new();

/// Starts the thread that watches `workers` others and the spare ones.
pub(super) fn start(workers: usize) {
    let started = Builder::new().name("watcher".to_owned());
    let started = started.spawn(move || watch(workers));
    match started {
        Ok(started) => drop(THREAD.set(started.thread().clone())),
        Err(_) => failure::panic(
            "the system did not start another thread for the tasks of the program: is there a \
             limit, such as `ulimit -u`?",
        ),
    }
}

/// Notes that a round begins on the thread of `queue`.
pub(super) fn begins(queue: Option<&Queue>) {
    if let Some(queue) = queue {
        queue.in_round.store(true, Ordering::SeqCst);
    }
    // It looks at `in_round` once more after it noted that it sleeps, so one of the two sees the other.
    if ASLEEP.load(Ordering::SeqCst)
        && ASLEEP.swap(false, Ordering::SeqCst)
        && let Some(watcher) = THREAD.get()
    {
        watcher.unpark();
    }
}

/// Notes that the round ended.
pub(super) fn ends(queue: Option<&Queue>) {
    if let Some(queue) = queue {
        queue.in_round.store(false, Ordering::SeqCst);
    }
}

/// Notes that the thread of `queue` begins to run something, or that this stopped.
pub(super) fn turn(queue: Option<&Queue>) {
    if let Some(queue) = queue {
        // Only the thread itself changes it.
        let turns = queue.turns.load(Ordering::Relaxed);
        queue.turns.store(turns.wrapping_add(1), Ordering::Release);
    }
}

/// What was seen at the last look at a line.
#[derive(Clone, Copy, Default)]
struct Seen {
    turns: u64,
    /// The turn of a thread that another one was woken for already.
    called_for: u64,
    waited: bool,
}

/// What a look found.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    /// No thread runs a round.
    Rest,
    Work,
    /// A long task holds up others. Lines in which somebody waits while the thread works through them are none: they are
    /// there all the time under load, and to look more often would not help.
    HeldUp,
}

fn watch(workers: usize) {
    spares::start(queues().len().saturating_sub(workers));
    let mut spares = Spares::new(workers);
    let mut seen = vec![Seen::default(); queues().len() + 1];
    let mut pause = SHORT;
    let mut quiet = 0;
    let mut rest = 0;
    loop {
        thread::sleep(pause);
        let (found, threads) = look(&mut seen);
        spares.after_look(threads);
        match found {
            Found::HeldUp => {
                pause = SHORT;
                quiet = 0;
                rest = 0;
            }
            Found::Work => {
                quiet += 1;
                rest = 0;
            }
            Found::Rest => {
                quiet += 1;
                rest += 1;
            }
        }
        if quiet > UNTIL_LONGER {
            pause = LONG.min(pause * 2);
        }
        if rest > UNTIL_ASLEEP {
            sleep();
            pause = SHORT;
            quiet = 0;
            rest = 0;
        }
    }
}

/// Sleeps until a round begins.
fn sleep() {
    ASLEEP.store(true, Ordering::SeqCst);
    if !is_at_rest() {
        ASLEEP.store(false, Ordering::SeqCst);
    }
    while ASLEEP.load(Ordering::SeqCst) {
        thread::park();
    }
}

/// Whether no thread runs a round, and nothing waits for one.
fn is_at_rest() -> bool {
    let rests = |queue: &Queue| queue.waiting() == 0 && !queue.in_round.load(Ordering::SeqCst);
    FOR_ALL.waiting() == 0 && queues().iter().all(rests)
}

/// Looks at all threads, and wakes one if somebody waits for longer than from one look to the next.
fn look(seen: &mut [Seen]) -> (Found, Threads) {
    let mut calls = false;
    let mut threads = Threads::default();
    let mut is_held_up = false;
    let Some((for_all, seen)) = seen.split_first_mut() else {
        return (Found::Rest, threads);
    };
    for (queue, seen) in queues().iter().zip(seen) {
        let turns = queue.turns.load(Ordering::Acquire);
        let waits = queue.waiting() > 0;
        let is_long = turns % 2 == 1 && turns == seen.turns;
        if !queue.rests.load(Ordering::SeqCst) {
            threads.active += 1;
            threads.held += usize::from(is_long);
        }
        let is_left = seen.waited && !queue.in_round.load(Ordering::SeqCst);
        if waits && (is_long || is_left) {
            queues::give_away(queue);
            calls = true;
        }
        if is_long && seen.called_for != turns {
            // It may be the one that waited for connections and timers.
            seen.called_for = turns;
            calls = true;
            is_held_up = true;
        }
        calls |= waits && seen.waited;
        seen.turns = turns;
        seen.waited = waits;
    }
    let waits = FOR_ALL.waiting() > 0;
    calls |= waits && for_all.waited;
    for_all.waited = waits;
    if calls && rounds::call_one_if_free() && is_held_up {
        return (Found::HeldUp, threads);
    }
    let found = if is_at_rest() {
        Found::Rest
    } else {
        Found::Work
    };
    (found, threads)
}
