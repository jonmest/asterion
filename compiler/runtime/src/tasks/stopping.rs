//! Whether the system asked the program to stop (PRG-05), and the stop signal that then passes
//! through the rest of `main`. The thread that waits for the signals of the system notes the
//! request here (`ask`); when the first task of a scheduler of `main` was cancelled so, its scope
//! gives back a stop signal of its own, which no handler of the program takes, so that the rest of
//! `main` stops as well and runs its `defer` expressions on the way out.

use std::ptr;
use std::sync::atomic::{AtomicI32, Ordering};

use asterion_runtime_objects::pair::Pair;

/// The signal that asked the program to stop, or 0.
static ASKED: AtomicI32 = AtomicI32::new(0);

/// The word at whose address the stop signal of a stopped `main` points. It is 0, so the stop
/// carries no object.
static MARK: u64 = 0;

/// The stop signal of a `main` that the system stopped.
fn stopped_signal() -> u64 {
    u64::try_from(ptr::addr_of!(MARK).addr()).unwrap_or(u64::MAX)
}

/// Notes that the system asked the program to stop with `signal`. Gives back whether it is the
/// first request.
pub(crate) fn ask(signal: i32) -> bool {
    ASKED
        .compare_exchange(0, signal, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
}

/// The signal that asked the program to stop, or 0.
pub(crate) fn asked() -> i32 {
    ASKED.load(Ordering::SeqCst)
}

/// What a scope of `main` gives back: if the system asked the program to stop, and the scope gave
/// nothing, the stop signal of a stopped `main`, which passes through the rest of it.
pub(super) fn after_scope(ended: Pair) -> Pair {
    if ASKED.load(Ordering::SeqCst) != 0 && ended.status == 0 && ended.value == 0 {
        return Pair {
            value: 0,
            status: stopped_signal(),
        };
    }
    ended
}

/// Whether `main` ended by the stop signal of a stopped `main`.
pub(crate) fn is_stopped(ended: Pair) -> bool {
    ended.status != 0 && ended.status == stopped_signal()
}
