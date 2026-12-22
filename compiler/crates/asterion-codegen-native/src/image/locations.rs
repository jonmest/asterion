//! Where code is, as Cranelift carries it from its instructions to the machine code: a number for
//! each instruction, from which the image gets the table of the lines (`lines.rs`).

use asterion_mir::SiteId;
use cranelift_codegen::ir::{Function, SourceLoc};

/// The bit of code that has no place of its own and comes after code at the place.
const AFTER: u32 = 1 << 31;

/// Whether code computes the value whose place it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// It does.
    Value,
    /// It has no place, such as that which lets go of a value, and comes after such code.
    After,
}

/// Makes the numbers of a function count from zero. Cranelift keeps each as the distance from the first
/// one, and forgets a number that is one below that, because the distance is then the one that it
/// uses for code without a number.
pub(crate) fn prepare(function: &mut Function) {
    function.params.ensure_base_srcloc(SourceLoc::new(0));
}

/// The number for the code that computes the value at a place. There is none if there are too many
/// places.
pub(crate) fn of_value(SiteId(site): SiteId) -> SourceLoc {
    // With all bits set, the number would be the one of code without a place.
    if site < AFTER - 1 {
        SourceLoc::new(site)
    } else {
        SourceLoc::default()
    }
}

/// The number for the code after the one with this number, up to the next code with a place.
pub(crate) fn after(location: SourceLoc) -> SourceLoc {
    match read(location) {
        Some((SiteId(site), _)) => SourceLoc::new(site | AFTER),
        None => location,
    }
}

/// The place that a number stands for.
pub(crate) fn read(location: SourceLoc) -> Option<(SiteId, Part)> {
    if location.is_default() {
        return None;
    }
    let bits = location.bits();
    let part = if bits & AFTER == 0 {
        Part::Value
    } else {
        Part::After
    };
    Some((SiteId(bits & !AFTER), part))
}

#[cfg(test)]
mod tests {
    use asterion_mir::SiteId;
    use cranelift_codegen::ir::SourceLoc;

    use super::{Part, after, of_value, read};

    // [PRG-55]
    #[test]
    fn a_place_survives_its_number() {
        let place = of_value(SiteId(7));
        assert_eq!(read(place), Some((SiteId(7), Part::Value)));
        assert_eq!(read(after(place)), Some((SiteId(7), Part::After)));
        assert_eq!(after(after(place)), after(place));
        assert_eq!(read(after(SourceLoc::default())), None);
        assert_eq!(read(of_value(SiteId(u32::MAX))), None);
    }
}
