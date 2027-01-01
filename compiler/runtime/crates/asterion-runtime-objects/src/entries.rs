//! How the program enters the runtime library, so that a signal handler finds the calls of the
//! program from anywhere in it (PRG-55, PRG-56).
//!
//! The library that comes with Rust and that of C use the register of the frame pointer for
//! something else, so a walk that starts from what a signal interrupted there breaks off or goes
//! wrong. So the program calls every function of its table through an *entry* (`entry!`): a few
//! instructions that note the call in two words of the thread, the frame pointer of the program and
//! the address that the call comes back to, and jump to the function. A walk starts there
//! (`interrupted` of `asterion-runtime-fibers`). The table is the only place that makes entries, so a new function has one too.
//!
//! The call that is noted is the last one, and it has not ended as long as the runtime library runs
//! on this stack. So code that lets the program run in between, by calling it or by switching to the
//! stack of a fiber, puts its own call back after that (`keeping`), also on another thread. A note
//! changes with one instruction there, so a signal never sees half of one.
//!
//! # Room on the stack
//! A program that runs out of stack does so in the deepest of its calls, and that is often one of ours (EXP-48). A signal
//! handler ends the task then, and nothing of what the function had begun is finished: a lock stays taken, and every other
//! task that wants it waits for ever, also the deferred code that shall still run. So a function touches the stack that it
//! may need before it takes anything. If the stack ends there, nothing was begun.
//!
//! What runs under a lock can ask as well, and must not end there. So the outer one always asks for more: an entry for 16
//! KiB, letting go of an object for `TO_LET_GO`, and the memory of blocks, which calls nobody, for `FOR_BLOCKS`. A pure
//! function leaves nothing begun if the stack ends inside of it, so its entry asks for no room.

use std::arch::{asm, global_asm};

// The words of the thread, in the assembler because only it can name them in the code of an entry.
// The section of the entries has a start and an end only if something is in it, which is not so in
// the tests of the crates below the table.
global_asm!(
    ".pushsection .tbss.asterion_noted, \"awT\", @nobits",
    ".p2align 4",
    ".globl asterion_noted",
    ".type asterion_noted, @object",
    ".size asterion_noted, 16",
    "asterion_noted:",
    ".zero 16",
    ".popsection",
    ".pushsection asterion_entries, \"ax\", @progbits",
    ".p2align 2",
    ".globl asterion_no_entry",
    "asterion_no_entry:",
    ".zero 4",
    ".popsection",
);

unsafe extern "C" {
    /// The linker gives these the first address of the section, and the one after it.
    static __start_asterion_entries: u8;
    static __stop_asterion_entries: u8;
    /// What is always in the section, and is no entry.
    static asterion_no_entry: u8;
}

/// The code of an entry: notes the call, asks for room on the stack if `$needs_room`, and jumps to the function `$inner`. The registers that it
/// changes are those that every call may change.
#[cfg(target_arch = "x86_64")]
#[doc(hidden)]
#[macro_export]
macro_rules! entry_code {
    ($inner:path, $needs_room:expr) => {
        ::std::arch::naked_asm!(
            "mov r11, qword ptr [rsp]",
            "mov qword ptr fs:[asterion_noted@tpoff], rbp",
            "mov qword ptr fs:[asterion_noted@tpoff + 8], r11",
            // See `Room on the stack` above.
            ".if {needs_room}",
            "test byte ptr [rsp - 4096], 0",
            "test byte ptr [rsp - 8192], 0",
            "test byte ptr [rsp - 12288], 0",
            "test byte ptr [rsp - 16384], 0",
            ".endif",
            "jmp {inner}",
            needs_room = const if $needs_room { 1 } else { 0 },
            inner = sym $inner,
        )
    };
}

/// The code of an entry: notes the call, asks for room on the stack if `$needs_room`, and jumps to the function `$inner`. The registers that it
/// changes are those that every call may change.
#[cfg(target_arch = "aarch64")]
#[doc(hidden)]
#[macro_export]
macro_rules! entry_code {
    ($inner:path, $needs_room:expr) => {
        ::std::arch::naked_asm!(
            "mrs x16, tpidr_el0",
            "add x16, x16, #:tprel_hi12:asterion_noted, lsl #12",
            "add x16, x16, #:tprel_lo12_nc:asterion_noted",
            "stp x29, x30, [x16]",
            // See `Room on the stack` above.
            ".if {needs_room}",
            "sub x16, sp, #16384",
            "ldr wzr, [x16]",
            "ldr wzr, [x16, #4096]",
            "ldr wzr, [x16, #8192]",
            "ldr wzr, [x16, #12288]",
            ".endif",
            "b {inner}",
            needs_room = const if $needs_room { 1 } else { 0 },
            inner = sym $inner,
        )
    };
}

/// The entry of the function `$inner` of the runtime library, for the program to call:
/// `entry!(exports::ast_print, (text), (), true)`. The last one says whether it needs room on the stack.
#[macro_export]
macro_rules! entry {
    ($inner:path, ($($parameter:ident),*), $returns:ty, $needs_room:expr) => {{
        #[unsafe(naked)]
        #[unsafe(link_section = "asterion_entries")]
        extern "C" fn entry($($parameter: u64),*) -> $returns {
            $crate::entry_code!($inner, $needs_room)
        }
        entry
    }};
}

/// The room to let go of an object whose end takes a lock.
pub(crate) const TO_LET_GO: usize = 8 * 1024;

/// The room to take blocks from other threads or from the system, or to give them back.
pub(crate) const FOR_BLOCKS: usize = 4 * 1024;

/// Ends the task here if `room` bytes of the stack are not there. For the ways to a lock that do not begin with an entry
/// that asks (`RuntimeFunction::needs_room`). It reads each page down to there, because the area that nobody may touch can
/// be as small as one, and takes no memory for them.
#[inline]
pub(crate) fn ask_for_room(room: usize) {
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

/// A call of the program into the runtime library: the two words that an entry notes. All zero if
/// there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noted {
    /// The frame pointer of the program at the call.
    pub base: u64,
    /// The address that the call comes back to.
    pub after: u64,
}

/// Runs `code`, in which the program may run and call the runtime library, and then notes the call
/// again that is noted now. `code` may end on another thread.
#[inline]
pub fn keeping<T>(code: impl FnOnce() -> T) -> T {
    let noted = noted();
    let result = code();
    note(noted);
    result
}

/// Where the note of this thread is, for a debugger, which reads it from outside (PRG-76). The thread
/// has it until it ends.
#[cfg(target_arch = "x86_64")]
#[must_use]
pub fn place() -> u64 {
    let place: u64;
    // SAFETY: the first word of a thread is its own address, and only that is read.
    unsafe {
        asm!(
            "mov {place}, qword ptr fs:[0]",
            "lea {place}, [{place} + asterion_noted@tpoff]",
            place = out(reg) place,
            options(nostack, readonly, preserves_flags),
        );
    };
    place
}

/// Where the note of this thread is, for a debugger, which reads it from outside (PRG-76). The thread
/// has it until it ends.
#[cfg(target_arch = "aarch64")]
#[must_use]
pub fn place() -> u64 {
    let place: u64;
    // SAFETY: it only calculates an address from the register of the thread.
    unsafe {
        asm!(
            "mrs {place}, tpidr_el0",
            "add {place}, {place}, #:tprel_hi12:asterion_noted, lsl #12",
            "add {place}, {place}, #:tprel_lo12_nc:asterion_noted",
            place = out(reg) place,
            options(nostack, nomem, preserves_flags),
        );
    };
    place
}

/// The call that is noted for this thread.
#[cfg(target_arch = "x86_64")]
#[inline]
#[must_use]
pub fn noted() -> Noted {
    let (base, after): (u64, u64);
    // SAFETY: it only reads the two words of this thread.
    unsafe {
        asm!(
            "mov {base}, qword ptr fs:[asterion_noted@tpoff]",
            "mov {after}, qword ptr fs:[asterion_noted@tpoff + 8]",
            base = out(reg) base,
            after = out(reg) after,
            options(nostack, readonly, preserves_flags),
        );
    };
    Noted { base, after }
}

/// Notes a call for this thread. The last instruction does it, so a signal sees the old or the new
/// call.
#[cfg(target_arch = "x86_64")]
#[inline]
pub fn note(call: Noted) {
    let Noted { base, after } = call;
    // SAFETY: it only writes the two words of this thread, which are at a multiple of 16.
    unsafe {
        asm!(
            "movq {both}, {base}",
            "movq {high}, {after}",
            "punpcklqdq {both}, {high}",
            "movaps xmmword ptr fs:[asterion_noted@tpoff], {both}",
            base = in(reg) base,
            after = in(reg) after,
            both = out(xmm_reg) _,
            high = out(xmm_reg) _,
            options(nostack, preserves_flags),
        );
    };
}

/// The call that is noted for this thread.
#[cfg(target_arch = "aarch64")]
#[inline]
#[must_use]
pub fn noted() -> Noted {
    let (base, after): (u64, u64);
    // SAFETY: it only reads the two words of this thread.
    unsafe {
        asm!(
            "mrs {place}, tpidr_el0",
            "add {place}, {place}, #:tprel_hi12:asterion_noted, lsl #12",
            "add {place}, {place}, #:tprel_lo12_nc:asterion_noted",
            "ldp {base}, {after}, [{place}]",
            place = out(reg) _,
            base = lateout(reg) base,
            after = lateout(reg) after,
            options(nostack, readonly, preserves_flags),
        );
    };
    Noted { base, after }
}

/// Notes a call for this thread. The last instruction does it, so a signal sees the old or the new
/// call.
#[cfg(target_arch = "aarch64")]
#[inline]
pub fn note(call: Noted) {
    let Noted { base, after } = call;
    // SAFETY: it only writes the two words of this thread.
    unsafe {
        asm!(
            "mrs {place}, tpidr_el0",
            "add {place}, {place}, #:tprel_hi12:asterion_noted, lsl #12",
            "add {place}, {place}, #:tprel_lo12_nc:asterion_noted",
            "stp {base}, {after}, [{place}]",
            place = out(reg) _,
            base = in(reg) base,
            after = in(reg) after,
            options(nostack, preserves_flags),
        );
    };
}

/// Whether an address is in the code of an entry, which has not noted its call yet.
#[must_use]
pub fn is_entry(address: u64) -> bool {
    let start = (&raw const __start_asterion_entries).addr();
    let end = (&raw const __stop_asterion_entries).addr();
    let none = (&raw const asterion_no_entry).addr();
    usize::try_from(address).is_ok_and(|address| (start..end).contains(&address) && address != none)
}

#[cfg(test)]
mod tests {
    use std::mem;
    use std::ptr::NonNull;

    use super::{Noted, is_entry, keeping, note, noted};

    /// Gives back the address that its call comes back to, as its entry noted it.
    extern "C" fn noted_after(_word: u64) -> u64 {
        noted().after
    }

    type Code = extern "C" fn(u64) -> u64;

    #[inline(never)]
    fn calls(code: Code) -> (u64, u64) {
        let first = code(1);
        (first, code(2))
    }

    fn address(code: Code) -> u64 {
        // SAFETY: a function pointer is never null and has the size of a `NonNull`.
        let code = unsafe { mem::transmute::<Code, NonNull<()>>(code) };
        u64::try_from(code.addr().get()).unwrap()
    }

    // [PRG-55]
    #[test]
    fn an_entry_notes_where_its_call_comes_back_to() {
        let entry: Code = entry!(noted_after, (word), u64, false);
        let (first, second) = calls(entry);
        assert_ne!(first, 0);
        assert!(first < second, "{first:#x} {second:#x}");
        assert!(is_entry(address(entry)));
        assert!(!is_entry(address(noted_after)));
        assert!(!is_entry(first));
    }

    // [PRG-55]
    #[test]
    fn the_call_around_other_code_is_noted_again_after_it() {
        let own = Noted { base: 16, after: 7 };
        note(own);
        let inner = keeping(|| {
            note(Noted { base: 8, after: 9 });
            noted()
        });
        assert_eq!(inner, Noted { base: 8, after: 9 });
        assert_eq!(noted(), own);
    }
}
