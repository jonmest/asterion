//! Turns a program that runs out of stack into a panic (EXP-48), instead of a crash.
//!
//! The stack of the program ends in a guard area that no one may touch. Touching it raises
//! `SIGSEGV`, and the handler here, which runs on a stack of its own, tells such a fault from any
//! other one and ends the process the way a panic does. A signal handler cannot unwind, so this is
//! the end of the process, which is what a panic is: a test runs in a process of its own. The
//! stack of a fiber ends in such a guard area as well, on whichever thread its code runs: every
//! thread that runs tasks has a stack for the handler, and notes the fiber that runs on it.

use std::cell::Cell;
use std::mem;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicUsize, Ordering};

use asterion_runtime_objects::{dumps, upward};

use crate::{frames, readable};

/// The message of the panic, the same as in the JavaScript target.
const MESSAGE: &[u8] = b"the program ran out of stack: too many calls are inside each other, as \
                         when a function calls itself without end";

/// The size of the stack that the handler runs on.
const SIGNAL_STACK: usize = 64 * 1024;

/// How far from the end of the stack a fault still counts as running out of it.
const REACH: usize = 1 << 20;

/// The type of a handler that is installed with `SA_SIGINFO`.
type Handler = extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void);

/// The lowest address of the usable stack of the program, or 0 as long as it is not known.
static LOW: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The lowest address of the usable stack of the fiber that runs on this thread now, or 0
    /// outside of fibers. It has no destructor, so the signal handler may read it.
    static FIBER_LOW: Cell<usize> = const { Cell::new(0) };
}

/// How much of the start of a stack the file about a crash has: enough for the calls of any program
/// that does not run out of stack.
const DUMPED: usize = 8 << 20;

/// Notes that the code of a fiber with a stack whose lowest usable address is `low` runs on this
/// thread now, or none if `low` is 0. Gives back the one before, to note again with `leave_fiber`
/// when the fiber stops running. Never inlined: the code of a fiber can go on on another thread after it waited, so the
/// place of the value of the thread is found anew at each call.
#[inline(never)]
#[must_use]
pub fn enter_fiber(low: usize) -> usize {
    FIBER_LOW.replace(low)
}

/// Notes again the fiber that `enter_fiber` gave back, when the fiber that it entered stops
/// running on this thread. Never inlined, as `enter_fiber`.
#[inline(never)]
pub fn leave_fiber(outer: usize) {
    FIBER_LOW.set(outer);
}

/// The lowest address of the usable stack of the fiber that runs on this thread now, or 0 outside of
/// fibers.
pub(crate) fn lowest() -> usize {
    FIBER_LOW.get()
}

/// Makes a full stack of the calling thread a panic, and of the fibers that run on it. Does
/// nothing if the system refuses.
pub fn guard_this_thread() {
    let Some(OwnStack { low, size }) = own_stack() else {
        return;
    };
    dumps::leave_out(
        ptr::without_provenance_mut(low),
        size.saturating_sub(DUMPED),
    );
    if !give_handler_a_stack() {
        return;
    }
    let mut action = empty_action();
    let handler: Handler = on_fault;
    // SAFETY: a function pointer is never null and has the size of a `NonNull`, which holds its address.
    let address = unsafe { mem::transmute::<Handler, NonNull<()>>(handler) };
    action.sa_sigaction = address.addr().get();
    action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
    // The handler reads the frames of the stack (`readable`), and so does the one of `SIGPROF`. If
    // that one came while this one runs, its fault would be a second one, and the system ends a
    // process that has a fault while its handler runs.
    // SAFETY: `sa_mask` is a valid set, empty so far, and `SIGPROF` is a valid signal.
    unsafe { libc::sigaddset(&raw mut action.sa_mask, libc::SIGPROF) };
    LOW.store(low, Ordering::Relaxed);
    // SAFETY: `action` is fully set, and `on_fault` has the signature that `SA_SIGINFO` requires.
    unsafe {
        libc::sigaction(libc::SIGSEGV, &raw const action, ptr::null_mut());
    }
}

/// Makes a full stack of the fibers that run on the calling thread a panic, after
/// `guard_this_thread` ran on the first one: the handler is the same for all threads, but each
/// one needs a stack for it.
pub fn guard_fibers_of_this_thread() {
    give_handler_a_stack();
}

fn empty_action() -> libc::sigaction {
    // SAFETY: an all-zero `sigaction` is a valid value; the fields that matter are set by the caller.
    unsafe { mem::zeroed() }
}

/// Gives the signal handler a stack of its own on the calling thread. Gives back whether it has one.
fn give_handler_a_stack() -> bool {
    // SAFETY: an anonymous private mapping of a new region; no existing memory is touched.
    let memory = unsafe {
        libc::mmap(
            ptr::null_mut(),
            SIGNAL_STACK,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if memory == libc::MAP_FAILED {
        return false;
    }
    // SAFETY: an all-zero `stack_t` is a valid value.
    let mut alternate: libc::stack_t = unsafe { mem::zeroed() };
    alternate.ss_sp = memory;
    alternate.ss_size = SIGNAL_STACK;
    // SAFETY: `alternate` describes the region mapped above, which lives as long as the process.
    unsafe { libc::sigaltstack(&raw const alternate, ptr::null_mut()) == 0 }
}

/// The stack of a thread.
struct OwnStack {
    /// Its lowest address.
    low: usize,
    size: usize,
}

/// The stack of the calling thread.
fn own_stack() -> Option<OwnStack> {
    // SAFETY: an all-zero `pthread_attr_t` is a valid value to pass to `pthread_getattr_np`.
    let mut attributes: libc::pthread_attr_t = unsafe { mem::zeroed() };
    // SAFETY: `pthread_self` has no preconditions.
    let thread = unsafe { libc::pthread_self() };
    // SAFETY: `attributes` is valid for writing, and the thread is the calling one.
    if unsafe { libc::pthread_getattr_np(thread, &raw mut attributes) } != 0 {
        return None;
    }
    let mut address = ptr::null_mut();
    let mut size = 0;
    // SAFETY: `attributes` was filled in above, and both outputs are valid for writing.
    let status = unsafe {
        libc::pthread_attr_getstack(&raw const attributes, &raw mut address, &raw mut size)
    };
    // SAFETY: `attributes` was filled in by `pthread_getattr_np` and is not used afterwards.
    unsafe {
        libc::pthread_attr_destroy(&raw mut attributes);
    }
    (status == 0).then_some(OwnStack {
        low: address.addr(),
        size,
    })
}

/// Whether a fault at this address is a touch of the guard area below the stack.
fn is_stack_overflow(fault: usize, low: usize) -> bool {
    low != 0 && fault >= low.saturating_sub(REACH) && fault < low.saturating_add(REACH)
}

/// The handler of `SIGSEGV`. It uses nothing that allocates or locks.
extern "C" fn on_fault(
    signal: libc::c_int,
    info: *mut libc::siginfo_t,
    context: *mut libc::c_void,
) {
    if readable::recover(context) {
        return;
    }
    if frames::is_walking() {
        // The panic goes on without the rest of its calls.
        upward::panic_from_signal(MESSAGE, context);
    }
    // SAFETY: with `SA_SIGINFO` the system passes a valid `siginfo_t` for this signal.
    let fault = unsafe { info.as_ref() }.map_or(0, |info| {
        // SAFETY: the signal is `SIGSEGV`, for which the address field is set.
        unsafe { info.si_addr() }.addr()
    });
    if is_stack_overflow(fault, LOW.load(Ordering::Relaxed))
        || is_stack_overflow(fault, FIBER_LOW.get())
    {
        upward::panic_from_signal(MESSAGE, context);
    }
    // SAFETY: restoring the default action of a signal; the fault repeats and ends the process.
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
    }
}

#[cfg(test)]
mod tests {
    use super::is_stack_overflow;

    // [EXP-48]
    #[test]
    fn a_fault_near_the_end_of_the_stack_is_an_overflow() {
        assert!(is_stack_overflow(0x10_0000 + 8, 0x20_0000));
        assert!(is_stack_overflow(0x20_0000 + 8, 0x20_0000));
    }

    // [EXP-48]
    #[test]
    fn other_faults_are_not() {
        assert!(!is_stack_overflow(0x10_0000 - 8, 0x20_0000));
        assert!(!is_stack_overflow(0x20_0000 + (1 << 21), 0x20_0000));
        assert!(!is_stack_overflow(0x20_0000, 0));
    }
}
