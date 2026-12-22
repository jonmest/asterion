//! Why and how the whole program stops before `main` ended (PRG-05, PRG-11): the system asked for
//! it, or the standard output cannot be written. The first task of `main` is cancelled then, and
//! `main` itself, outside of every scope, is stopped here: where it waits, and at its next operation
//! that waits or writes. It then gets a stop signal of its own, which no handler of the program
//! takes, so that the rest of `main` stops as well and runs its `defer` expressions on the way out.

use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use asterion_runtime_objects::pair::Pair;
use tokio::sync::Notify;

use super::running::{self, answer};
use super::scopes::{Cancel, State};
use super::{Clock, Id, cancel, registry, with};

/// Why the program stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// The system asked for it with this signal, or would have ended it with the signal.
    Signal(i32),
    /// Text for the standard output was lost.
    LostOutput,
}

/// The number of the signal that asked the program to stop, `LOST_OUTPUT`, or 0.
static ASKED: AtomicI32 = AtomicI32::new(0);
const LOST_OUTPUT: i32 = -1;

/// Whether `main`, outside of every scope, got its stop signal or has ended: it is not stopped
/// again while its deferred code runs.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// How deep `main`, outside of every scope, is in deferred code with effects, where it is not
/// stopped.
static DEFERS: AtomicU32 = AtomicU32::new(0);

/// Wakes `main` while it sleeps outside of every scope, and while it waits there for work.
static SLEEP: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());
static WORK: Notify = Notify::const_new();

/// The word at whose address the stop signal of a stopped `main` points. It is 0, so the stop
/// carries no object.
static MARK: u64 = 0;

/// The stop signal of a `main` that is stopped.
fn stopped_signal() -> u64 {
    u64::try_from(ptr::addr_of!(MARK).addr()).unwrap_or(u64::MAX)
}

/// Stops the program, unless it stops already. Gives back whether this was the first request.
pub fn ask(request: Request) -> bool {
    let number = match request {
        Request::Signal(signal) => signal,
        Request::LostOutput => LOST_OUTPUT,
    };
    let first = ASKED.compare_exchange(0, number, Ordering::SeqCst, Ordering::SeqCst);
    if first.is_err() {
        return false;
    }
    with(|world| {
        let schedulers = world.schedulers.values();
        let roots: Vec<Id> = schedulers
            .filter(|found| found.clock == Clock::Real)
            .map(|found| found.root)
            .collect();
        // A scope of deferred code of `main` runs to its end.
        if can_stop() {
            for root in roots {
                cancel::cancel_task(world, root);
            }
        }
    });
    drop(SLEEP.0.lock());
    SLEEP.1.notify_all();
    WORK.notify_waiters();
    true
}

/// Why the program stops, if it does.
pub fn asked() -> Option<Request> {
    match ASKED.load(Ordering::SeqCst) {
        0 => None,
        LOST_OUTPUT => Some(Request::LostOutput),
        signal => Some(Request::Signal(signal)),
    }
}

/// Whether `main` outside of every scope would stop now, if it was asked to.
fn can_stop() -> bool {
    !STOPPED.load(Ordering::SeqCst) && DEFERS.load(Ordering::SeqCst) == 0
}

/// Whether the program was asked to stop, and `main` has not stopped yet and may do so.
pub(super) fn must_stop() -> bool {
    asked().is_some() && can_stop()
}

/// Whether the code that runs is `main` outside of every task, and has to stop.
fn must_stop_here() -> bool {
    must_stop() && running::running_task().is_none()
}

/// For code outside of every task: the stop signal of `main`, if it has to stop here.
pub fn stop_main_here() -> Option<Pair> {
    must_stop_here().then(stop_main)
}

/// What an operation gives back that writes and does not wait: the stop signal of the task or of
/// `main`, if the program was asked to stop.
#[must_use]
pub fn after_writing() -> Pair {
    if asked().is_none() {
        return answer(0);
    }
    let stop = match running::innermost(&|_| true) {
        Some(task) if task.clock == Clock::Real => task.cell.stop_if_cancelled(),
        Some(_) => None,
        None => stop_main_here(),
    };
    stop.unwrap_or(answer(0))
}

/// Waits for `time` outside of every task, unless `main` is stopped: then its stop signal.
pub(super) fn sleep(time: Duration) -> Pair {
    let end = Instant::now() + time;
    let mut asleep = SLEEP.0.lock().unwrap_or_else(PoisonError::into_inner);
    loop {
        if let Some(stop) = stop_main_here() {
            return stop;
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return answer(0);
        }
        let woken = SLEEP.1.wait_timeout(asleep, left);
        asleep = woken.unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// Ends when `main`, which waits for work outside of every task, has to stop. `stop_main` then gives
/// its stop signal.
pub async fn main_must_stop() {
    loop {
        let woken = WORK.notified();
        if must_stop_here() {
            return;
        }
        woken.await;
    }
}

/// Counts the deferred code with effects that `main` runs outside of every scope.
pub(super) fn main_defers(change: i32) {
    let changed = |depth: u32| Some(depth.saturating_add_signed(change));
    let _before = DEFERS.fetch_update(Ordering::SeqCst, Ordering::SeqCst, changed);
}

/// Notes that `main` has ended, so there is nothing left to stop.
pub fn main_ended() {
    STOPPED.store(true, Ordering::SeqCst);
}

/// Whether code that was asked to stop goes on without coming to a place where it can: a task, or
/// `main` outside of every scope, calculates.
#[must_use]
pub fn calculates() -> bool {
    let mut in_scope = false;
    for (_, task) in registry::all_tasks(Clock::Real) {
        let hot = task.hot();
        if matches!(hot.state, State::Running) && hot.cancel == Cancel::Asked && hot.defers == 0 {
            return true;
        }
        in_scope |= !matches!(hot.state, State::Done);
    }
    !in_scope && must_stop()
}

/// Stops `main`: gives the stop signal that passes through the rest of it. For the end of a scope of
/// `main` whose first task was cancelled, and after `main_must_stop`.
pub fn stop_main() -> Pair {
    STOPPED.store(true, Ordering::SeqCst);
    Pair {
        value: 0,
        status: stopped_signal(),
    }
}
