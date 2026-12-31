//! The functions that compiled code calls around deferred code with effects, which a cancelled task
//! still runs to its end.

use std::sync::Arc;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;

use crate::cells::Cell;
use crate::{natives, running, stopping};

/// Deferred code with effects starts to run: the task that runs it is not cancelled
/// until it ends (EFF-36).
pub extern "C" fn ast_defer_enter() {
    defers(1);
}

/// Deferred code with effects ended, in a block that the stop with `value` and `signal`
/// leaves, or none if `signal` is 0. Gives back the stop signal of the task if it was
/// cancelled while the code ran, and then lets go of `value` if it is an object.
#[must_use]
pub extern "C" fn ast_defer_leave(value: u64, signal: u64) -> Pair {
    defers(-1);
    let of_task = running::look(|running| running.map(|running| running.cell.stop_after_defers()));
    let stop = of_task.unwrap_or_else(stopping::stop_main_here);
    let Some(stop) = stop else {
        return running::answer(0);
    };
    // The stop of the task goes on in place of the one that left the block.
    if signal != 0 {
        ast_stop_replaced(value, signal);
    }
    stop
}

/// Another stop goes on in place of the one with `value` and `signal`: lets go of `value` if it is
/// an object.
pub extern "C" fn ast_stop_replaced(value: u64, signal: u64) {
    let stop = Pair {
        value,
        status: signal,
    };
    if natives::stop_results(stop) == Results::Objects {
        objects::release(value);
    }
}

/// Whether a task was asked to stop while it waits for work that it does not leave.
#[derive(Clone)]
pub struct Asked(Option<Arc<Cell>>);

impl Asked {
    /// Whether the work may end early, because its task stops after it in any case.
    #[must_use]
    pub fn is_now(&self) -> bool {
        self.0.as_ref().is_some_and(|cell| cell.is_asked())
    }
}

/// Runs work that changes something outside of the program, such as a file, and that nobody can take back: a task
/// that is cancelled meanwhile stops after it, and not while it goes on, or it could change what the program
/// wrote later (EFF-36). Gives back what the work gave and the stop signal of the task, or only that if the task
/// was cancelled before.
///
/// # Errors
/// The stop signal of the task.
pub fn to_the_end<T>(work: impl FnOnce(Asked) -> T) -> Result<(T, Option<Pair>), Pair> {
    let Some(running) = running::innermost(&|_| true) else {
        return match stopping::stop_main_here() {
            Some(stop) => Err(stop),
            None => Ok((work(Asked(None)), None)),
        };
    };
    // Deferred code runs to its end, also if the task was asked to stop before.
    if running.cell.hot().defers > 0 {
        return Ok((work(Asked(None)), None));
    }
    if let Some(stop) = running.cell.stop_if_cancelled() {
        return Err(stop);
    }
    defers(1);
    let value = work(Asked(Some(Arc::clone(&running.cell))));
    defers(-1);
    Ok((value, running.cell.stop_after_defers()))
}

/// Runs work that waits, but that says nothing of it to the program: a task that is cancelled does not stop there, as in
/// deferred code.
pub fn without_stop<T>(work: impl FnOnce() -> T) -> T {
    defers(1);
    let value = work();
    defers(-1);
    value
}

/// How much deferred code the innermost task runs now, if a task runs.
#[must_use]
pub fn defers_now() -> Option<u32> {
    running::look(|running| running.map(|running| running.cell.hot().defers))
}

/// Sets how much deferred code the innermost task runs back to what `defers_now` gave: a caught
/// panic leaves deferred code without saying so (MOD-30).
pub fn restore_defers(depth: Option<u32>) {
    running::look(|running| {
        if let (Some(depth), Some(running)) = (depth, running) {
            running.cell.hot().defers = depth;
        }
    });
}

/// Counts the deferred code that the innermost task runs, or `main` outside of every scope.
fn defers(change: i32) {
    let of_task = running::look(|running| {
        running.map(|running| {
            let mut hot = running.cell.hot();
            hot.defers = hot.defers.saturating_add_signed(change);
        })
    });
    if of_task.is_none() {
        stopping::main_defers(change);
    }
}
