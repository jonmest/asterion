//! The part of DWARF that says how to get from a function to its caller (`.debug_frame`): where
//! the frame of the caller is, and where the registers are that the function saved.

use asterion_abi::Machine;

use super::bytes::Bytes;
use super::code::{Code, FrameStep};
use crate::problem::Made;

// The names in the standard are `DW_CFA_...`.
const ADVANCE: u8 = 4;
/// With the number of the register after it, which has room for every one.
const SAVED_IN_ANY: u8 = 5;
const SAME_VALUE: u8 = 8;
const REMEMBER: u8 = 0x0a;
const RESTORE: u8 = 0x0b;
const FRAME: u8 = 0x0c;
const FRAME_REGISTER: u8 = 0x0d;
const FRAME_OFFSET: u8 = 0x0e;
/// With the number of the register in the lower bits.
const SAVED: u8 = 0x80;
const NOTHING: u8 = 0;

/// The numbers that DWARF gives the registers of a machine, and what the stack looks like when a
/// function starts.
struct Registers {
    stack: u8,
    frame: u8,
    /// The address that a function comes back to.
    after: u8,
    /// How many bytes a call puts on the stack.
    pushed: u8,
    /// The end of a function, and where in it the frame of the caller is back.
    end: &'static [u8],
    back_at: usize,
}

fn registers(machine: Machine) -> Registers {
    match machine {
        // `mov rsp, rbp`, `pop rbp`, `ret`
        Machine::X64 => Registers {
            stack: 7,
            frame: 6,
            after: 16,
            pushed: 8,
            end: &[0x48, 0x89, 0xec, 0x5d, 0xc3],
            back_at: 4,
        },
        // `ldp x29, x30, [sp], #16`, `ret`
        Machine::Arm64 => Registers {
            stack: 31,
            frame: 29,
            after: 30,
            pushed: 0,
            end: &[0xfd, 0x7b, 0xc1, 0xa8, 0xc0, 0x03, 0x5f, 0xd6],
            back_at: 4,
        },
    }
}

/// The number of the register that holds the address of the frame.
pub(super) fn frame_register(machine: Machine) -> u8 {
    registers(machine).frame
}

/// The section while it is written.
pub(super) struct Frames {
    machine: Machine,
    section: Bytes,
}

impl Frames {
    /// Starts with what all functions have in common.
    pub(super) fn new(machine: Machine) -> Made<Frames> {
        let registers = registers(machine);
        let mut section = Bytes::default();
        let length = section.room()?;
        section.word(u32::MAX);
        section.byte(3);
        section.byte(0);
        section.number(1);
        // Places in the frame are counted in words, downwards.
        section.signed(-8);
        section.number(u64::from(registers.after));
        section.byte(FRAME);
        section.number(u64::from(registers.stack));
        section.number(u64::from(registers.pushed));
        if registers.pushed > 0 {
            section.byte(SAVED | registers.after);
            section.number(1);
        }
        finish_entry(&mut section, length)?;
        Ok(Frames { machine, section })
    }

    /// Adds code that leaves the stack and the registers as they are: that of the entries of the
    /// runtime library, which each jump to one of its functions.
    pub(super) fn add_entries(&mut self, address: u64, size: u64) -> Made<()> {
        let length = self.section.room()?;
        self.section.word(0);
        self.section.long(address);
        self.section.long(size);
        finish_entry(&mut self.section, length)
    }

    /// Adds a function whose code starts at an address.
    pub(super) fn add(&mut self, address: u64, bytes: &[u8], code: &Code) -> Made<()> {
        let registers = registers(self.machine);
        let section = &mut self.section;
        let length = section.room()?;
        section.word(0);
        section.long(address);
        section.long(u64::try_from(bytes.len()).unwrap_or_default());
        let mut at = 0;
        for made in &code.frame {
            advance(section, &mut at, made.after);
            match made.step {
                FrameStep::Pushed { size } => {
                    section.byte(FRAME_OFFSET);
                    section.number(u64::from(size));
                    section.byte(SAVED | registers.frame);
                    section.number(2);
                    section.byte(SAVED | registers.after);
                    section.number(1);
                }
                FrameStep::Framed => {
                    section.byte(FRAME_REGISTER);
                    section.number(u64::from(registers.frame));
                }
                FrameStep::Saved { register, below } => {
                    section.byte(SAVED_IN_ANY);
                    section.number(u64::from(register));
                    section.number(u64::from(below / 8));
                }
            }
        }
        for start in ends(bytes, registers.end) {
            let back = start + u32::try_from(registers.back_at).unwrap_or_default();
            advance(section, &mut at, back);
            section.byte(REMEMBER);
            section.byte(FRAME);
            section.number(u64::from(registers.stack));
            section.number(u64::from(registers.pushed));
            section.byte(SAME_VALUE);
            section.number(u64::from(registers.frame));
            if registers.pushed == 0 {
                section.byte(SAME_VALUE);
                section.number(u64::from(registers.after));
            }
            let after = start + u32::try_from(registers.end.len()).unwrap_or_default();
            advance(section, &mut at, after);
            section.byte(RESTORE);
        }
        finish_entry(section, length)
    }

    pub(super) fn finish(self) -> Bytes {
        self.section
    }
}

/// Goes on to a place in the code of the function.
fn advance(section: &mut Bytes, at: &mut u32, to: u32) {
    if to > *at {
        section.byte(ADVANCE);
        section.word(to - *at);
        *at = to;
    }
}

/// Fills an entry up to a multiple of 8 bytes, and writes its length.
fn finish_entry(section: &mut Bytes, length: u32) -> Made<()> {
    while !section.0.len().is_multiple_of(8) {
        section.byte(NOTHING);
    }
    section.fill_length(length)
}

/// Where the code of a function has these bytes.
fn ends(code: &[u8], end: &[u8]) -> Vec<u32> {
    let found = code.windows(end.len()).enumerate();
    let found = found.filter(|(_, window)| *window == end);
    found
        .filter_map(|(position, _)| u32::try_from(position).ok())
        .collect()
}
