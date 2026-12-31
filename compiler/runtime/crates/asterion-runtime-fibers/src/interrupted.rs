//! Where a thread was when a signal interrupted it: in the code of the program or in the runtime
//! library, and which call of the program is around that. The calls around that one are found
//! through the frames on the stack (`frames`).
//!
//! What the register of the frame pointer holds is known only in the code of the program and in an
//! entry (`entries`). Anywhere else the call comes from the note of the last entry, if that call
//! has not ended. If nothing is known, there is no call: a walk from any other number could find
//! calls that ended long ago.

use std::sync::atomic::{AtomicU64, Ordering};

use asterion_runtime_objects::entries::{self, Noted};
use asterion_runtime_objects::memory;

use crate::frames::Frame;
use crate::{readable, stack};

/// The code of the program: its first address, and the one after it.
static CODE: (AtomicU64, AtomicU64) = (AtomicU64::new(0), AtomicU64::new(0));

/// Notes where the code of the program is.
pub fn set_code(start: u64, end: u64) {
    CODE.0.store(start, Ordering::Relaxed);
    CODE.1.store(end, Ordering::Relaxed);
}

/// Whether the call that comes back to an address is in the code of the program.
pub(crate) fn is_code(after: u64) -> bool {
    after > CODE.0.load(Ordering::Relaxed) && after <= CODE.1.load(Ordering::Relaxed)
}

/// What a signal interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interrupted {
    /// If it was the code of the program: the address after the first byte of the instruction, as
    /// if a call there came back to it.
    pub(crate) here: Option<u64>,
    /// The innermost call that is known and has not ended: the one of the function of the program
    /// that was interrupted, or the one of the program into the runtime library.
    pub call: Option<Frame>,
}

/// What a processor holds at an instruction, as far as it matters here.
#[derive(Debug, Clone, Copy)]
struct Registers {
    /// The address of the instruction.
    instruction: u64,
    /// The frame pointer, or any other number in code that keeps none.
    base: u64,
    /// The lowest address of the stack that is used.
    stack: u64,
    /// Where the function comes back to, at its first and at its last instruction.
    back: u64,
}

impl Interrupted {
    /// What a signal interrupted, from the third argument of its handler.
    #[must_use]
    pub fn from_signal(context: *const libc::c_void) -> Option<Interrupted> {
        // SAFETY: with `SA_SIGINFO` the system passes a valid `ucontext_t` as the third argument.
        let context = unsafe { context.cast::<libc::ucontext_t>().as_ref() }?;
        Some(Interrupted::at(registers(context)?))
    }

    fn at(registers: Registers) -> Interrupted {
        let here = registers.instruction.wrapping_add(1);
        if is_code(here) {
            let call =
                around(registers).or_else(|| Frame::of(registers.base, here).outer_if_there());
            return Interrupted {
                here: Some(here),
                call,
            };
        }
        let call = if entries::is_entry(registers.instruction) {
            Some(Frame::of(registers.base, registers.back))
        } else {
            open(entries::noted(), registers.stack)
        };
        Interrupted { here: None, call }
    }
}

/// The noted call, unless there is none or it has ended: then the stack does not reach down to its
/// frame any more. A call on another stack waits for the fiber that runs on this one.
fn open(noted: Noted, stack: u64) -> Option<Frame> {
    let Noted { base, after } = noted;
    let is_on_this_stack = usize::try_from(base).is_ok_and(|base| base >= stack::lowest());
    let is_open = after != 0 && (base > stack || !is_on_this_stack);
    is_open.then(|| Frame::of(base, after))
}

/// The call of the function of the program that was interrupted, if the function has no frame yet or
/// none any more: at the two instructions that make the frame, and at the one that comes back.
fn around(registers: Registers) -> Option<Frame> {
    let Registers {
        instruction,
        base,
        stack,
        back,
    } = registers;
    match Edge::of(memory::bytes(instruction, 0, 4))? {
        Edge::NoFrame => Some(Frame::of(base, back)),
        Edge::HalfFrame => Some(Frame::of(
            readable::word(stack),
            readable::word(stack.wrapping_add(8)),
        )),
    }
}

/// An instruction at the start or the end of a function of the program, where the register of the
/// frame pointer is still or again that of the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    /// The two words of the frame are not on the stack.
    NoFrame,
    /// The two words are the last ones on the stack.
    HalfFrame,
}

impl Edge {
    #[cfg(target_arch = "x86_64")]
    fn of(code: &[u8]) -> Option<Edge> {
        match *code {
            // `push rbp`, and `ret`.
            [0x55 | 0xc3, ..] => Some(Edge::NoFrame),
            // `mov rbp, rsp`.
            [0x48, 0x89, 0xe5, ..] => Some(Edge::HalfFrame),
            _ => None,
        }
    }

    #[cfg(target_arch = "aarch64")]
    fn of(code: &[u8]) -> Option<Edge> {
        match u32::from_le_bytes(code.try_into().ok()?) {
            // `stp x29, x30, [sp, #-16]!`, and `ret`.
            0xa9bf_7bfd | 0xd65f_03c0 => Some(Edge::NoFrame),
            // `mov x29, sp`.
            0x9100_03fd => Some(Edge::HalfFrame),
            _ => None,
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn registers(context: &libc::ucontext_t) -> Option<Registers> {
    let register = |register: libc::c_int| {
        let register = usize::try_from(register).ok()?;
        let value = context.uc_mcontext.gregs.get(register)?;
        Some(value.cast_unsigned())
    };
    let stack = register(libc::REG_RSP)?;
    Some(Registers {
        instruction: register(libc::REG_RIP)?,
        base: register(libc::REG_RBP)?,
        stack,
        back: readable::word(stack),
    })
}

#[cfg(target_arch = "aarch64")]
fn registers(context: &libc::ucontext_t) -> Option<Registers> {
    Some(Registers {
        instruction: context.uc_mcontext.pc,
        base: *context.uc_mcontext.regs.get(29)?,
        stack: context.uc_mcontext.sp,
        back: *context.uc_mcontext.regs.get(30)?,
    })
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::entries::{self, Noted};
    use asterion_runtime_objects::entry;

    use super::{Edge, Interrupted, Registers, open, set_code};
    use crate::frames::{self, Frame};

    /// What a signal finds that comes in code of the library of Rust or C, which holds something
    /// else than a frame pointer in the register.
    fn in_other_code(stack: u64) -> Interrupted {
        Interrupted::at(Registers {
            instruction: 1,
            base: 0xdead_bee8,
            stack,
            back: 0,
        })
    }

    /// Whether the call of this function and the one around that are found from other code.
    extern "C" fn finds_its_call(caller: u64) -> u64 {
        let Noted { after, .. } = entries::noted();
        set_code(after - 1, after);
        let here = 0_u64;
        let stack = u64::try_from((&raw const here).addr()).unwrap();
        let found = in_other_code(stack);
        assert_eq!(found.here, None);
        let calls = frames::walk(found.call.unwrap()).map(|call| call.after);
        assert_eq!(calls.take(2).collect::<Vec<_>>(), [after, caller]);
        // As the last call, but of code that is deeper in the stack than where the signal comes.
        assert_eq!(in_other_code(u64::MAX).call, None);
        1
    }

    #[inline(never)]
    fn program(entry: extern "C" fn(u64) -> u64) -> u64 {
        let caller = Frame::here();
        entry(caller.after)
    }

    // [PRG-55]
    #[test]
    fn a_call_is_found_from_code_without_a_frame_pointer() {
        let entry = entry!(finds_its_call, (caller), u64, false);
        assert_eq!(program(entry), 1);
    }

    // [PRG-55]
    #[test]
    fn a_call_that_ended_is_not_found() {
        let noted = |base, after| Noted { base, after };
        assert_eq!(open(noted(0, 0), 100), None);
        assert_eq!(open(noted(200, 5), 100), Some(Frame::of(200, 5)));
        assert_eq!(open(noted(90, 5), 100), None);
    }

    // [PRG-55]
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn a_function_without_its_frame_is_known_by_its_instruction() {
        assert_eq!(Edge::of(&[0x55, 0x48, 0x89, 0xe5]), Some(Edge::NoFrame));
        assert_eq!(Edge::of(&[0x48, 0x89, 0xe5, 0x41]), Some(Edge::HalfFrame));
        assert_eq!(Edge::of(&[0xc3, 0, 0, 0]), Some(Edge::NoFrame));
        assert_eq!(Edge::of(&[0x48, 0x89, 0xec, 0x5d]), None);
    }
}
