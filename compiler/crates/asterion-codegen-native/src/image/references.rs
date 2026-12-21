//! How the code of each machine refers to a place in the image.

use cranelift_codegen::binemit::Reloc;

use crate::problem::{self, Made, Problem};

/// The bytes of memory that an `adrp` of arm64 counts in, whatever the size of a page is.
const STEP: i64 = 4096;

/// What a reference puts into the code.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Resolved {
    /// The distance to the place, in the 4 bytes there.
    Distance(i32),
    /// The address of the place, in the 8 bytes there.
    Address,
    /// Bits of the instruction there.
    Bits(u32),
}

/// What the reference at `at` to `target` puts into the code. Both are places in the image, which
/// starts at a multiple of `STEP` in memory.
pub(super) fn resolve(kind: Reloc, at: i64, target: i64) -> Made<Resolved> {
    let distance = target - at;
    if matches!(
        kind,
        Reloc::X86PCRel4 | Reloc::X86CallPCRel4 | Reloc::X86CallPLTRel4
    ) {
        let distance = i32::try_from(distance).map_err(problem::too_large)?;
        return Ok(Resolved::Distance(distance));
    }
    if kind == Reloc::Abs8 {
        return Ok(Resolved::Address);
    }
    if kind == Reloc::Arm64Call {
        return Ok(Resolved::Bits(signed_bits(distance / 4, 26)?));
    }
    if kind == Reloc::Aarch64AdrPrelPgHi21 {
        let steps = target.div_euclid(STEP) - at.div_euclid(STEP);
        let bits = signed_bits(steps, 21)?;
        // The lowest two bits have a place of their own.
        return Ok(Resolved::Bits((bits & 3) << 29 | (bits >> 2) << 5));
    }
    if kind == Reloc::Aarch64AddAbsLo12Nc {
        let rest = u32::try_from(target.rem_euclid(STEP)).map_err(problem::too_large)?;
        return Ok(Resolved::Bits(rest << 10));
    }
    Err(Problem::Relocation(format!("{kind:?}")))
}

/// The lowest `width` bits of a number that fits in them with its sign.
fn signed_bits(number: i64, width: u32) -> Made<u32> {
    let half = 1_i64 << (width - 1);
    if !(-half..half).contains(&number) {
        return Err(Problem::TooLarge);
    }
    u32::try_from(number.rem_euclid(2 * half)).map_err(problem::too_large)
}

#[cfg(test)]
mod tests {
    use cranelift_codegen::binemit::Reloc;

    use super::{Resolved, resolve};

    /// The instruction of arm64 whose other bits are `base`, with the reference in it.
    fn instruction(base: u32, kind: Reloc, at: i64, target: i64) -> u32 {
        let Resolved::Bits(bits) = resolve(kind, at, target).unwrap() else {
            panic!("{kind:?} is not in an instruction")
        };
        base | bits
    }

    // [ARC-18]
    #[test]
    fn references_of_arm64_are_what_an_assembler_writes() {
        // `bl .+8`, `bl .-4`
        let call = |at, target| instruction(0x9400_0000, Reloc::Arm64Call, at, target);
        assert_eq!(call(0x10000, 0x10008), 0x9400_0002);
        assert_eq!(call(0x10004, 0x10000), 0x97ff_ffff);
        // `adrp x0, .+0x5000`, and one step back from the start of a step.
        let page = |at, target| instruction(0x9000_0000, Reloc::Aarch64AdrPrelPgHi21, at, target);
        assert_eq!(page(0x10ffc, 0x15008), 0xb000_0020);
        assert_eq!(page(0x11000, 0x10fff), 0xf0ff_ffe0);
        // `add x0, x0, #0xff8`
        let rest = instruction(0x9100_0000, Reloc::Aarch64AddAbsLo12Nc, 0, 0x15ff8);
        assert_eq!(rest, 0x913f_e000);
    }

    // [ARC-18]
    #[test]
    fn a_call_that_is_too_far_is_refused() {
        assert!(resolve(Reloc::Arm64Call, 0, (1 << 27) - 4).is_ok());
        assert!(resolve(Reloc::Arm64Call, 0, 1 << 27).is_err());
        assert!(resolve(Reloc::Arm64Call, 1 << 27, 0).is_ok());
    }
}
