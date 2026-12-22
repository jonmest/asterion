//! The calls that have not ended, which a panic lists (MODE-42), found through the frames on the
//! stack. This is the only place that knows how a machine keeps them.
//!
//! Compiled code and the runtime library keep a frame pointer: a register that holds the address of
//! two words on the stack, the frame pointer of the caller and the address that the function comes
//! back to. So the calls are a list, and going through it needs no other table. The list goes on
//! from the stack of a fiber to the code that runs the fiber. The one of a task ends at the
//! function of the task, so `linked` leads it on to the code that opened the scope of the task,
//! which waits until the task ends.
//!
//! The library that comes with Rust keeps no frame pointer. A function of it that calls back into
//! this one could leave another number in the register, so a walk can touch memory that is not
//! there. `is_walking` says so to the handler of that fault (`stack`), which ends the process.

use std::arch::asm;
use std::hint;
use std::iter;
use std::ops::Range;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use asterion_runtime_objects::memory;

use crate::readable;

/// The frame pointer of the function that this is written in.
#[cfg(target_arch = "x86_64")]
macro_rules! frame_pointer {
    () => {{
        let pointer: u64;
        // SAFETY: it only copies a register.
        unsafe { asm!("mov {}, rbp", out(reg) pointer, options(nomem, nostack, preserves_flags)) };
        pointer
    }};
}

/// The frame pointer of the function that this is written in.
#[cfg(target_arch = "aarch64")]
macro_rules! frame_pointer {
    () => {{
        let pointer: u64;
        // SAFETY: it only copies a register.
        unsafe { asm!("mov {}, x29", out(reg) pointer, options(nomem, nostack, preserves_flags)) };
        pointer
    }};
}

/// The thread whose panic goes through its calls now, as the address of its `HERE`, or 0. Only one
/// panic does so at a time, and other threads run meanwhile.
static WALKING: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Its address tells the threads apart. It has no destructor, so a signal handler may use it.
    static HERE: u8 = const { 0 };
}

/// A number for this thread, which is not 0.
fn this_thread() -> usize {
    HERE.with(|here| ptr::from_ref(here).addr())
}

/// A call that has not ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Frame {
    /// The frame pointer of the code that made the call.
    base: u64,
    /// The address in that code that the call comes back to.
    pub after: u64,
}

impl Frame {
    /// The call of the function that calls this.
    #[inline(never)]
    #[must_use]
    pub fn here() -> Frame {
        let own = Frame::at(frame_pointer!());
        own.outer().unwrap_or(own)
    }

    /// The code that a signal interrupted, from the third argument of the handler.
    #[must_use]
    pub fn interrupted(context: *const libc::c_void) -> Option<Frame> {
        // SAFETY: with `SA_SIGINFO` the system passes a valid `ucontext_t` as the third argument.
        let context = unsafe { context.cast::<libc::ucontext_t>().as_ref() }?;
        interrupted_frame(context)
    }

    /// The call around this one: the one of the function that made it.
    #[must_use]
    pub fn outer(self) -> Option<Frame> {
        let is_frame = self.base != 0 && self.base.is_multiple_of(8);
        is_frame.then(|| Frame::at(self.base))
    }

    /// `outer` for a walk that may start anywhere: it touches only memory that is there.
    fn outer_if_there(self) -> Option<Frame> {
        let after = readable::word(self.base.wrapping_add(8));
        (after != 0).then(|| Frame::of(readable::word(self.base), after))
    }

    /// The call with these two words.
    pub(crate) fn of(base: u64, after: u64) -> Frame {
        Frame { base, after }
    }

    /// The two words of the call.
    pub(crate) fn words(self) -> (u64, u64) {
        (self.base, self.after)
    }

    /// Whether the code that made the call has its frame on this stack.
    pub(crate) fn is_on(self, stack: &Range<usize>) -> bool {
        usize::try_from(self.base).is_ok_and(|base| stack.contains(&base))
    }

    fn at(base: u64) -> Frame {
        Frame {
            base: memory::read(base, 0),
            after: memory::read(base, 8),
        }
    }
}

/// The most calls that `walk` goes through.
const MOST_STEPS: usize = 4096;

/// The calls from `start` on, the innermost first. Unlike the walk of a panic, this one may start
/// from what a signal interrupted, and end too early or go wrong without harm.
pub(crate) fn walk(start: Frame) -> impl Iterator<Item = Frame> {
    iter::successors(Some(start), |frame| frame.outer_if_there()).take(MOST_STEPS)
}

/// Runs `code`, whose calls lead on to `outer` and not to the caller of this function.
#[inline(never)]
pub fn linked<T>(outer: Frame, code: impl FnOnce() -> T) -> T {
    // The two words of a frame, whose address is the frame pointer that `code` finds.
    let outer = hint::black_box(&outer);
    let own = frame_pointer!();
    let caller = memory::read(own, 0);
    // This function reads its saved frame pointer only when it ends, and has it back by then.
    memory::write(own, 0, memory::address(ptr::from_ref(outer).cast_mut()));
    let result = code();
    memory::write(own, 0, caller);
    result
}

/// Runs `walk`, which goes through calls: a fault in it is not one of the program.
pub fn walking<T>(walk: impl FnOnce() -> T) -> T {
    WALKING.store(this_thread(), Ordering::Relaxed);
    let result = walk();
    WALKING.store(0, Ordering::Relaxed);
    result
}

/// Notes that a panic does not go through its calls any more, after a fault in one.
pub fn stop_walking() {
    WALKING.store(0, Ordering::Relaxed);
}

/// Whether a panic of this thread goes through its calls now.
pub fn is_walking() -> bool {
    WALKING.load(Ordering::Relaxed) == this_thread()
}

/// The frame of the code that a signal interrupted.
#[cfg(target_arch = "x86_64")]
fn interrupted_frame(context: &libc::ucontext_t) -> Option<Frame> {
    let register = |register: libc::c_int| {
        let register = usize::try_from(register).ok()?;
        let value = context.uc_mcontext.gregs.get(register)?;
        Some(value.cast_unsigned())
    };
    Some(Frame {
        base: register(libc::REG_RBP)?,
        after: register(libc::REG_RIP)?,
    })
}

/// The frame of the code that a signal interrupted.
#[cfg(target_arch = "aarch64")]
fn interrupted_frame(context: &libc::ucontext_t) -> Option<Frame> {
    Some(Frame {
        base: *context.uc_mcontext.regs.get(29)?,
        after: context.uc_mcontext.pc,
    })
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::{Frame, linked, walk};
    use crate::stack;

    #[inline(never)]
    fn frames_from_here() -> Vec<Frame> {
        iter::successors(Some(Frame::here()), |frame| frame.outer())
            .take(20)
            .collect()
    }

    // [MODE-42]
    #[test]
    fn linked_code_leads_on_to_the_frame_that_it_was_given() {
        let outer = Frame {
            base: 0,
            after: 1234,
        };
        let (found, caller) = linked(outer, || (frames_from_here(), 7));
        assert_eq!(caller, 7);
        assert!(found.contains(&outer), "{found:?}");
        assert_eq!(found.last(), Some(&outer));
    }

    // [PRG-55]
    #[test]
    fn a_walk_from_any_number_ends() {
        stack::guard_this_thread();
        for base in [1, 8, 1 << 45, u64::MAX, u64::MAX - 7] {
            let start = Frame { base, after: 9 };
            assert_eq!(walk(start).collect::<Vec<_>>(), [start]);
        }
        let around = Frame::here();
        assert_eq!(walk(around).nth(1), around.outer());
    }
}
