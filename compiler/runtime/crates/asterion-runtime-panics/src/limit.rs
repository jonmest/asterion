//! How long a program that panicked waits for the deferred code of its other tasks (EFF-35).
//!
//! The clock is the alarm of the system, whose handler ends the process: it also comes when every
//! thread is busy or waits for a lock that the code that panicked never gives back, and a signal
//! handler may set it.

use std::mem;
use std::ptr::{self, NonNull};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::failure;

/// The seconds from the first panic to the end of the program, as on JavaScript.
const SECONDS: u32 = 5;

static STARTED: AtomicBool = AtomicBool::new(false);

/// Ends the process when the time is up, unless it ends before. The time of a program starts once.
pub(crate) fn start() {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    // SAFETY: an all-zero `sigaction` is a valid value; the fields that matter are set below.
    let mut action: libc::sigaction = unsafe { mem::zeroed() };
    let handler: extern "C" fn(libc::c_int) = time_is_up;
    // SAFETY: a function pointer is never null and has the size of a `NonNull`.
    let address = unsafe { mem::transmute::<extern "C" fn(libc::c_int), NonNull<()>>(handler) };
    action.sa_sigaction = address.addr().get();
    // A thread that runs a fiber may have little room left on its stack.
    action.sa_flags = libc::SA_ONSTACK;
    // SAFETY: `action` is fully set, and `time_is_up` has the signature of a handler.
    unsafe { libc::sigaction(libc::SIGALRM, &raw const action, ptr::null_mut()) };
    // SAFETY: an all-zero `sigset_t` is a valid value.
    let mut set: libc::sigset_t = unsafe { mem::zeroed() };
    // SAFETY: `set` is valid for writing.
    unsafe { libc::sigemptyset(&raw mut set) };
    // SAFETY: `set` was made empty above.
    unsafe { libc::sigaddset(&raw mut set, libc::SIGALRM) };
    // Whoever started the program may have blocked the signal.
    // SAFETY: `pthread_sigmask` changes the mask of the calling thread only.
    unsafe { libc::pthread_sigmask(libc::SIG_UNBLOCK, &raw const set, ptr::null_mut()) };
    // SAFETY: `alarm` has no conditions.
    unsafe { libc::alarm(SECONDS) };
}

/// What is still done when the program ends at once after a panic.
static LAST: OnceLock<fn()> = OnceLock::new();

/// Has `last` called when the program ends at once after a panic, where `failure::at_end` is not. It runs in a signal
/// handler, so it may only use what is safe there. The first one stays.
pub fn at_once(last: fn()) {
    LAST.get_or_init(|| last);
}

/// Ends the process at once. Safe in a signal handler.
pub(crate) fn end_now() -> ! {
    if let Some(last) = LAST.get() {
        last();
    }
    // SAFETY: `_exit` ends the process at once and is safe in a signal handler.
    unsafe { libc::_exit(failure::PANICKED) }
}

/// The handler of the alarm. What waits in standard output is lost: another thread may hold it.
extern "C" fn time_is_up(_: libc::c_int) {
    end_now()
}
