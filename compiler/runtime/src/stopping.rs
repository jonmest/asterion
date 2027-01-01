//! Stopping the program before `main` ended (PRG-05, PRG-11): the system asks for it, with Ctrl-C,
//! `SIGTERM`, or `SIGHUP`, or text for the standard output is lost. `main` is stopped as a task that
//! is cancelled (`tasks::ask`), so its pending `defer` expressions run, and then the program ends by
//! the same signal, or with exit code 1. Before that, its web servers finish the requests that run
//! (PRG-18), its servers of gRPC the calls (PRG-237), and its members of groups of Kafka the messages
//! that are in work (PRG-131). A second signal ends the program at once, and so does code that goes on
//! calculating. There is no time limit for the `defer` expressions. And `SIGQUIT` (PRG-55): a person
//! asks what every task does, which is written to the standard error, and the program goes on.
//!
//! The signals are blocked on every thread, and one thread of its own waits for them.

use std::env;
use std::ffi::OsStr;
use std::mem;
use std::ptr;
use std::thread;
use std::time::Duration;

use asterion_runtime_http as http;
use asterion_runtime_inspect as inspect;
use asterion_runtime_io as io;
use asterion_runtime_panics::{console, failure};
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Request;

use crate::exports;

/// What happens on Ctrl-C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interrupts {
    /// It asks the program to stop.
    Handled,
    /// It is as the system left it, in a program that is built for a debugger: that one stops the
    /// program where it is, and would never see a signal that a thread waits for (PRG-76).
    LeftToDebugger,
}

/// The signals that ask for something. `SIGHUP`, which comes when the terminal is closed, is not
/// among them for a program that `nohup` started to go on after that.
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
    if !is_ignored(libc::SIGHUP) {
        // SAFETY: as above.
        unsafe { libc::sigaddset(&raw mut set, libc::SIGHUP) };
    }
    set
}

/// Whether the one who started the program has it ignore a signal.
fn is_ignored(signal: i32) -> bool {
    // SAFETY: an all-zero `sigaction` is a valid value.
    let mut action: libc::sigaction = unsafe { mem::zeroed() };
    // SAFETY: a null pointer means that nothing changes, and `action` is valid for writing.
    let asked = unsafe { libc::sigaction(signal, ptr::null(), &raw mut action) };
    asked == 0 && action.sa_sigaction == libc::SIG_IGN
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
        .spawn(move || wait_for_signals(set));
    drop(started);
}

/// Ends this program with the `asterion` that started it, if that one says that it waits: it gives
/// its process in `ASTERION_PARENT`. However `asterion` ends, no program is left behind.
pub(crate) fn end_with_asterion() {
    let parent = env::var_os("ASTERION_PARENT");
    if let Some(parent) = parent.as_deref().and_then(parent_of) {
        end_with(parent, libc::SIGTERM);
    }
}

/// The process that `asterion` named in `ASTERION_PARENT`, if the text is a number.
fn parent_of(text: &OsStr) -> Option<libc::pid_t> {
    text.to_str()?.parse().ok()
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
fn wait_for_signals(set: libc::sigset_t) {
    let mut is_asked = false;
    loop {
        let mut signal = 0;
        // SAFETY: `set` holds signals that every thread blocks, and `signal` is valid for writing.
        if unsafe { libc::sigwait(&raw const set, &raw mut signal) } != 0 {
            continue;
        }
        if signal == libc::SIGQUIT {
            // With an empty line after it, so that one text after another can be read.
            console::print_error_line(inspect::text_of_tasks().as_bytes());
        } else if is_asked || tasks::asked().is_some() {
            end_now(Request::Signal(signal));
        } else {
            is_asked = true;
            finish_and_ask(Request::Signal(signal));
        }
    }
}

/// Has the servers finish the requests and the calls of gRPC that run, and the members of groups of Kafka
/// their messages, all at the same time, and then stops the program. The thread that waits for signals goes on meanwhile.
fn finish_and_ask(request: Request) {
    let finishing = move || {
        let beside = |name: &str, finish: fn()| {
            let thread = thread::Builder::new().name(format!("asterion-finish-{name}"));
            thread.spawn(finish).ok()
        };
        let others = [
            beside("kafka", exports::finish_kafka),
            beside("grpc", exports::finish_grpc),
        ];
        http::finish();
        for other in others.into_iter().flatten() {
            drop(other.join());
        }
        ask(request);
    };
    let started = thread::Builder::new()
        .name("asterion-finish".to_owned())
        .spawn(finishing);
    if started.is_err() {
        ask(request);
    }
}

/// Stops the program, unless it stops already, and ends it if it only calculates.
pub(crate) fn ask(request: Request) {
    if tasks::ask(request) {
        let watching = thread::Builder::new()
            .name("asterion-stop".to_owned())
            .spawn(move || end_what_calculates(request));
        drop(watching);
    }
}

/// How often it is looked at whether a program that has to stop only calculates, and how many times
/// after each other that has to be so for the program to end at once: for 2 seconds.
const LOOK: Duration = Duration::from_millis(100);
const LOOKS: u32 = 20;

/// Ends the program at once when code that has to stop goes on without coming to a place where it
/// can. Deferred code has no time limit.
fn end_what_calculates(request: Request) {
    let mut looks = 0;
    while looks < LOOKS {
        thread::sleep(LOOK);
        looks = if tasks::calculates() { looks + 1 } else { 0 };
    }
    end_now(request)
}

/// After `main` ended: if the program was asked to stop, it ends now, for the reason that it was
/// asked for.
pub(crate) fn after_main() {
    tasks::main_ended();
    if let Some(request) = tasks::asked() {
        failure::last_things();
        end(request);
    }
}

/// Ends the program without waiting for anything.
fn end_now(request: Request) -> ! {
    io::end_processes_now();
    end(request)
}

fn end(request: Request) -> ! {
    match request {
        Request::Signal(signal) => failure::end_by(signal),
        Request::LostOutput => {
            // SAFETY: `_exit` ends the process at once. What waits for the standard output cannot
            // be written.
            unsafe { libc::_exit(failure::FAILED) }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::parent_of;

    // [PRG-05]
    #[test]
    fn the_parent_is_a_process_number() {
        assert_eq!(parent_of(OsStr::new("123")), Some(123));
        assert_eq!(parent_of(OsStr::new("")), None);
        assert_eq!(parent_of(OsStr::new("none")), None);
    }
}
