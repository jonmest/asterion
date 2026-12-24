//! The functions that compiled code calls around deferred code with effects, which a cancelled task
//! still runs to its end.

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;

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
    let stop = match running::innermost(&|_| true) {
        Some(running) => running.cell.stop_if_cancelled(),
        None => stopping::stop_main_here(),
    };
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

/// How much deferred code the innermost task runs now, if a task runs.
#[must_use]
pub fn defers_now() -> Option<u32> {
    let running = running::innermost(&|_| true)?;
    Some(running.cell.hot().defers)
}

/// Sets how much deferred code the innermost task runs back to what `defers_now` gave: a caught
/// panic leaves deferred code without saying so (MOD-30).
pub fn restore_defers(depth: Option<u32>) {
    let (Some(depth), Some(running)) = (depth, running::innermost(&|_| true)) else {
        return;
    };
    running.cell.hot().defers = depth;
}

/// Counts the deferred code that the innermost task runs, or `main` outside of every scope.
fn defers(change: i32) {
    if let Some(running) = running::innermost(&|_| true) {
        let mut hot = running.cell.hot();
        hot.defers = hot.defers.saturating_add_signed(change);
    } else {
        stopping::main_defers(change);
    }
}
