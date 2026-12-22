//! Reads memory that may not be there. The walk through the calls of code that a signal interrupted
//! can come to a frame of the library that comes with Rust, which keeps no frame pointer, so that
//! the next address is any number (`frames`). The function that reads is two instructions of our
//! own, so the handler of `SIGSEGV` (`stack`) knows a fault in it by its address, and goes on after
//! it with another result. This needs no call of the system, so a signal handler may do it.

use std::arch::global_asm;
use std::mem;
use std::ptr::NonNull;

// The function takes an address and another word, and gives back the word at the address. After a
// fault it goes on at the second label, which gives back the other word.
#[cfg(target_arch = "x86_64")]
global_asm!(
    ".pushsection .text.asterion_word_or, \"ax\", @progbits",
    ".globl asterion_word_or",
    ".globl asterion_word_or_failed",
    "asterion_word_or:",
    "mov rax, qword ptr [rdi]",
    "ret",
    "asterion_word_or_failed:",
    "mov rax, rsi",
    "ret",
    ".popsection",
);

#[cfg(target_arch = "aarch64")]
global_asm!(
    ".pushsection .text.asterion_word_or, \"ax\", @progbits",
    ".p2align 2",
    ".globl asterion_word_or",
    ".globl asterion_word_or_failed",
    "asterion_word_or:",
    "ldr x0, [x0]",
    "ret",
    "asterion_word_or_failed:",
    "mov x0, x1",
    "ret",
    ".popsection",
);

unsafe extern "C" {
    fn asterion_word_or(address: u64, other: u64) -> u64;
    fn asterion_word_or_failed();
}

/// The types of the two functions.
type Read = unsafe extern "C" fn(u64, u64) -> u64;
type Failed = unsafe extern "C" fn();

/// The word at `address`, or 0 if there is no memory that can be read. Only once
/// `stack::guard_this_thread` installed the handler; before, such a fault ends the process.
#[must_use]
pub(crate) fn word(address: u64) -> u64 {
    if !address.is_multiple_of(8) {
        return 0;
    }
    // SAFETY: the function reads one aligned word and changes nothing. If there is no memory, the
    // handler of the fault goes on after the read.
    unsafe { asterion_word_or(address, 0) }
}

/// In the handler of `SIGSEGV`, whose third argument is `context`: whether the fault was in `word`,
/// which then goes on without the word once the handler returns.
pub(crate) fn recover(context: *mut libc::c_void) -> bool {
    // SAFETY: with `SA_SIGINFO` the system passes a valid `ucontext_t`, which only the handler uses.
    let Some(context) = (unsafe { context.cast::<libc::ucontext_t>().as_mut() }) else {
        return false;
    };
    let read: Read = asterion_word_or;
    // SAFETY: a function pointer is never null and has the size of a `NonNull`, which holds its address.
    let read = unsafe { mem::transmute::<Read, NonNull<()>>(read) };
    let failed: Failed = asterion_word_or_failed;
    // SAFETY: as above.
    let failed = unsafe { mem::transmute::<Failed, NonNull<()>>(failed) };
    let address = |code: NonNull<()>| code.addr().get().try_into().ok();
    let Some(next) = next_instruction(context) else {
        return false;
    };
    let (Some(read), Some(failed)) = (address(read), address(failed)) else {
        return false;
    };
    if *next != read {
        return false;
    }
    *next = failed;
    true
}

/// The instruction that the interrupted code goes on with.
#[cfg(target_arch = "x86_64")]
fn next_instruction(context: &mut libc::ucontext_t) -> Option<&mut i64> {
    let register = usize::try_from(libc::REG_RIP).ok()?;
    context.uc_mcontext.gregs.get_mut(register)
}

/// The instruction that the interrupted code goes on with.
#[cfg(target_arch = "aarch64")]
fn next_instruction(context: &mut libc::ucontext_t) -> Option<&mut u64> {
    Some(&mut context.uc_mcontext.pc)
}

#[cfg(test)]
mod tests {
    use super::word;
    use crate::stack;

    // [PRG-55]
    #[test]
    fn a_word_that_is_not_there_is_zero() {
        stack::guard_this_thread();
        let there = 77_u64;
        let address = u64::try_from((&raw const there).addr()).unwrap();
        assert_eq!(word(address), 77);
        for other in [0, 8, address + 1, 1 << 46, 0xdead_beef_dead_bee0] {
            assert_eq!(word(other), 0, "{other:#x}");
        }
    }
}
