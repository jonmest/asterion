//! Room on the stack for the runtime library (EXP-48).
//!
//! A program that runs out of stack does so in the deepest of its calls, and that is often one of ours. A signal handler
//! ends the task then, and nothing of what the function had begun is finished: a lock stays taken, and every other task
//! that wants it waits for ever, also the deferred code that shall still run. So a function touches the stack that it
//! may need before it takes anything. If the stack ends there, nothing was begun.
//!
//! What runs under a lock can ask as well, and must not end there. So the outer one always asks for more: an entry for 16
//! KiB (`entry!`), letting go of an object for `TO_LET_GO`, and the memory of blocks, which calls nobody, for `FOR_BLOCKS`.

use std::arch::asm;

/// The room to let go of an object whose end takes a lock.
pub(crate) const TO_LET_GO: usize = 8 * 1024;

/// The room to take blocks from other threads or from the system, or to give them back.
pub(crate) const FOR_BLOCKS: usize = 4 * 1024;

/// Ends the task here if `room` bytes of the stack are not there. For the ways to a lock that do not begin with an entry
/// that asks (`RuntimeFunction::needs_room`). It reads each page down to there, because the area that nobody may touch can
/// be as small as one, and takes no memory for them.
#[inline]
pub(crate) fn ask(room: usize) {
    if cfg!(miri) {
        return;
    }
    let mut below = 0;
    while below < room {
        below += 4096;
        // SAFETY: it only reads a byte of the stack of this thread, or of the area at its end, where the fault is the
        // panic of a full stack. The code after it does not see the byte.
        unsafe { read_below(below) };
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
unsafe fn read_below(bytes: usize) {
    // SAFETY: as in `ask`.
    unsafe {
        asm!("neg {at}", "test byte ptr [rsp + {at}], 0", at = inout(reg) bytes => _, options(nostack, readonly));
    }
}

#[cfg(target_arch = "aarch64")]
#[inline]
unsafe fn read_below(bytes: usize) {
    // SAFETY: as in `ask`.
    unsafe {
        asm!("sub {at}, sp, {at}", "ldrb wzr, [{at}]", at = inout(reg) bytes => _, options(nostack, readonly));
    }
}
