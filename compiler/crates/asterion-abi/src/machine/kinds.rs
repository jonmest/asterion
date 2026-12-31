//! The machines that native programs are built for.

/// A kind of machine that runs native programs. All of them run Linux and store the lowest byte of
/// a word first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Machine {
    /// x86-64.
    X64,
    /// 64-bit ARM, which other tools call `aarch64`.
    Arm64,
}

impl Machine {
    /// Every machine.
    pub const ALL: [Machine; 2] = [Machine::X64, Machine::Arm64];

    /// The machine that this code runs on, or `None` if no native program runs there.
    #[must_use]
    pub const fn here() -> Option<Machine> {
        if !cfg!(target_os = "linux") {
            None
        } else if cfg!(target_arch = "x86_64") {
            Some(Machine::X64)
        } else if cfg!(target_arch = "aarch64") {
            Some(Machine::Arm64)
        } else {
            None
        }
    }

    /// The name of the machine for `--target`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Machine::X64 => "linux-x64",
            Machine::Arm64 => "linux-arm64",
        }
    }

    /// The largest size that a page of memory has on the machine, which the parts of an image
    /// start at. A kernel for arm64 uses pages of 4, 16, or 64 KiB, and one image runs on all.
    #[must_use]
    pub const fn page(self) -> u64 {
        match self {
            Machine::X64 => 4 * 1024,
            Machine::Arm64 => 64 * 1024,
        }
    }

    /// How many registers the code of the machine has for what a function gives back that gives more than a value and a
    /// stop signal. A word that is a number with a point is in one of these as well.
    #[must_use]
    pub const fn result_registers(self) -> usize {
        match self {
            Machine::X64 => 8,
            // Cranelift keeps `x0` and `x1` for something else in such calls.
            Machine::Arm64 => 6,
        }
    }

    /// The machine that the ELF executable in `bytes` is for, or `None` if it is for another one
    /// or is no such executable.
    #[must_use]
    pub fn of_executable(bytes: &[u8]) -> Option<Machine> {
        if !bytes.starts_with(b"\x7fELF\x02\x01") {
            return None;
        }
        match bytes.get(18..20)? {
            [0x3e, 0] => Some(Machine::X64),
            [0xb7, 0] => Some(Machine::Arm64),
            _ => None,
        }
    }
}

/// How many words of an object a function can give back in its place. The stop signal has a register too. The number is
/// that of the machine with the fewest registers, so that a program is the same MIR on each.
pub const RESULT_WORDS: usize = {
    let (x64, arm64) = (
        Machine::X64.result_registers(),
        Machine::Arm64.result_registers(),
    );
    let fewest = if x64 < arm64 { x64 } else { arm64 };
    fewest - 1
};

#[cfg(test)]
mod tests {
    use super::{Machine, RESULT_WORDS};

    // [ARC-18]
    #[test]
    fn the_words_of_an_object_and_a_stop_signal_have_registers_on_each_machine() {
        for machine in Machine::ALL {
            assert!(RESULT_WORDS < machine.result_registers(), "{machine:?}");
        }
    }

    // [ARC-18]
    #[test]
    fn an_executable_says_which_machine_it_is_for() {
        let mut bytes = b"\x7fELF\x02\x01".to_vec();
        bytes.resize(64, 0);
        assert_eq!(Machine::of_executable(&bytes), None);
        for (code, machine) in [(0x3e, Machine::X64), (0xb7, Machine::Arm64)] {
            *bytes.get_mut(18).unwrap() = code;
            assert_eq!(Machine::of_executable(&bytes), Some(machine));
        }
        assert_eq!(Machine::of_executable(b"#!/bin/sh"), None);
    }
}
