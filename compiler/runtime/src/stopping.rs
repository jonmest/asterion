//! Ctrl-C and `SIGTERM` (PRG-05): the system asks the program to stop. `main` is stopped as a task
//! that is cancelled, so its pending `defer` expressions run, and when its tasks ended, the program
//! ends by the same signal, as on JavaScript. A second request ends the program at once. As on
//! JavaScript, there is no time limit for the `defer` expressions. And `SIGQUIT` (PRG-55): a person
//! asks what every task does, which is written to the standard error, and the program goes on.
//!
//! The signals are blocked on every thread, and one thread of its own waits for them and notes a
//! request to stop with the tasks (`tasks::ask`), which stop `main`.

use std::env;
use std::mem;
use std::ptr;
use std::thread;

use asterion_runtime_inspect as inspect;
use asterion_runtime_io as io;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::console;
use asterion_runtime_tasks as tasks;

/// What happens on Ctrl-C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interrupts {
    /// It asks the program to stop.
    Handled,
    /// It is as the system left it, in a program that is built for a debugger: that one stops the
    /// program where it is, and would never see a signal that a thread waits for (PRG-76).
    LeftToDebugger,
}

/// The set of the signals that are waited for.
fn signals(interrupts: Interrupts) -> libc::sigset_t {
    // SAFETY: an all-zero `sigset_t` is a valid value, which `sigemptyset` sets anew.
    let mut set: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `set` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut set) };
    if interrupts == Interrupts::Handled {
        // SAFETY: `set` was made empty above.
        unsafe { libc::sigaddset(&raw mut set, libc::SIGINT) };
    }
    // SAFETY: as above.
    unsafe { libc::sigaddset(&raw mut set, libc::SIGTERM) };
    // SAFETY: as above.
    unsafe { libc::sigaddset(&raw mut set, libc::SIGQUIT) };
    set
}

/// Blocks the signals on the calling thread, and on every thread that it starts from now on,
/// and starts the thread that waits for them. Called before any other thread starts.
pub(crate) fn install(interrupts: Interrupts) {
    let set = signals(interrupts);
    // SAFETY: `pthread_sigmask` changes the mask of the calling thread only.
    let blocked =
        unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, ptr::null_mut()) };
    if blocked != 0 {
        return;
    }
    let started = thread::Builder::new()
        .name("asterion-signals".to_owned())
        .spawn(move || wait_for_signals(interrupts));
    drop(started);
}

/// Ends this program with the `asterion` that started it, if that one says that it waits: it gives
/// its process in `ASTERION_PARENT`. However `asterion` ends, no program is left behind.
pub(crate) fn end_with_asterion() {
    let parent = env::var("ASTERION_PARENT").ok();
    if let Some(parent) = parent.and_then(|parent| parent.parse().ok()) {
        end_with(parent, libc::SIGTERM);
    }
}

/// Asks the system to send `signal` to this process when the thread of `parent` that started it
/// ends. If `parent` ended before that, this process ends now.
pub(crate) fn end_with(parent: libc::pid_t, signal: i32) {
    // SAFETY: `prctl` with `PR_SET_PDEATHSIG` changes only what happens to this process later.
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, signal) };
    // SAFETY: `getppid` has no conditions.
    if unsafe { libc::getppid() } != parent {
        // SAFETY: `_exit` ends the process, which nobody waits for any more.
        unsafe { libc::_exit(128 + signal) }
    }
}

/// Waits for the signals: the first request to stop stops `main`, and the second one ends the
/// program.
fn wait_for_signals(interrupts: Interrupts) {
    let set = signals(interrupts);
    loop {
        let mut signal = 0;
        // SAFETY: `set` holds signals that every thread blocks, and `signal` is valid for writing.
        if unsafe { libc::sigwait(&raw const set, &raw mut signal) } != 0 {
            continue;
        }
        if signal == libc::SIGQUIT {
            // With an empty line after it, so that one text after another can be read.
            console::print_error_line(inspect::text_of_tasks().as_bytes());
            continue;
        }
        let first = tasks::ask(signal);
        if !first || !tasks::stop_main() {
            io::end_processes_now();
            end_by(signal);
        }
    }
}

/// After `main` ended: if the system asked the program to stop, it ends now, by the signal that
/// asked, as on JavaScript. Gives back whether `main` ended by the stop signal of a stopped `main`,
/// which is no failure, when the system did not ask.
pub(crate) fn after_main(ended: Pair) -> bool {
    let signal = tasks::asked();
    if signal != 0 {
        io::end_processes();
        end_by(signal);
    }
    tasks::is_stopped(ended)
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
