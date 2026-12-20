//! Ctrl-C and `SIGTERM` (PRG-05): the system asks the program to stop. `main` is stopped as a task
//! that is cancelled, so its pending `defer` expressions run, and when its tasks ended, the program
//! ends by the same signal, as on JavaScript. A second request ends the program at once. As on
//! JavaScript, there is no time limit for the `defer` expressions.
//!
//! The two signals are blocked on every thread, and one thread of its own waits for them. When the
//! first task of a scheduler of `main` was cancelled so, the scope gives back a stop signal of its
//! own, which no handler of the program takes, so that the rest of `main` stops as well and runs
//! its `defer` expressions on the way out.

use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread;

use crate::table::Pair;
use crate::{console, tasks};

/// The signal that asked the program to stop, or 0.
static ASKED: AtomicI32 = AtomicI32::new(0);

/// The word at whose address the stop signal of a stopped `main` points. It is 0, so the stop
/// carries no object.
static MARK: u64 = 0;

/// The stop signal of a `main` that the system stopped.
fn stopped_signal() -> u64 {
    u64::try_from(ptr::addr_of!(MARK).addr()).unwrap_or(u64::MAX)
}

/// The set of the two signals.
fn signals() -> libc::sigset_t {
    // SAFETY: an all-zero `sigset_t` is a valid value, which `sigemptyset` sets anew.
    let mut set: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `set` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut set) };
    // SAFETY: `set` was made empty above.
    unsafe { libc::sigaddset(&raw mut set, libc::SIGINT) };
    // SAFETY: as above.
    unsafe { libc::sigaddset(&raw mut set, libc::SIGTERM) };
    set
}

/// Blocks the two signals on the calling thread, and on every thread that it starts from now on,
/// and starts the thread that waits for them. Called before any other thread starts.
pub(crate) fn install() {
    let set = signals();
    // SAFETY: `pthread_sigmask` changes the mask of the calling thread only.
    let blocked =
        unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, ptr::null_mut()) };
    if blocked != 0 {
        return;
    }
    let started = thread::Builder::new()
        .name("asterion-signals".to_owned())
        .spawn(wait_for_signals);
    drop(started);
}

/// Waits for the signals: the first one stops `main`, the second one ends the program.
fn wait_for_signals() {
    let set = signals();
    loop {
        let mut signal = 0;
        // SAFETY: `set` holds signals that every thread blocks, and `signal` is valid for writing.
        if unsafe { libc::sigwait(&raw const set, &raw mut signal) } != 0 {
            continue;
        }
        let first = ASKED
            .compare_exchange(0, signal, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok();
        if !first || !tasks::stop_main() {
            end_by(signal);
        }
    }
}

/// What a scope of `main` gives back: if the system asked the program to stop, and the scope gave
/// nothing, the stop signal of a stopped `main`, which passes through the rest of it.
pub(crate) fn after_scope(ended: Pair) -> Pair {
    if ASKED.load(Ordering::SeqCst) != 0 && ended.status == 0 && ended.value == 0 {
        return Pair {
            value: 0,
            status: stopped_signal(),
        };
    }
    ended
}

/// After `main` ended: if the system asked the program to stop, it ends now, by the signal that
/// asked, as on JavaScript. Gives back whether `main` ended by the stop signal of a stopped `main`,
/// which is no failure, when the system did not ask.
pub(crate) fn after_main(ended: Pair) -> bool {
    let signal = ASKED.load(Ordering::SeqCst);
    if signal != 0 {
        end_by(signal);
    }
    ended.status != 0 && ended.status == stopped_signal()
}

/// Ends the process by `signal`, as its default action does, after writing what waits.
fn end_by(signal: i32) -> ! {
    console::flush();
    // SAFETY: the default action of the signal, which ends the process.
    unsafe { libc::signal(signal, libc::SIG_DFL) };
    // SAFETY: an all-zero `sigset_t` is a valid value, which `sigemptyset` sets anew.
    let mut set: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `set` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut set) };
    // SAFETY: `set` was made empty above.
    unsafe { libc::sigaddset(&raw mut set, signal) };
    // SAFETY: `pthread_sigmask` changes the mask of the calling thread only.
    unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &raw const set, ptr::null_mut()) };
    // SAFETY: sends the signal to this thread, which no longer blocks it.
    unsafe { libc::raise(signal) };
    // SAFETY: `_exit` ends the process at once, should the signal not have done so.
    unsafe { libc::_exit(128 + signal) }
}
