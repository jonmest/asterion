//! The places of the code of the program, for profiles: which function and line each address belongs
//! to (`asterion_abi::Lines`).

use std::sync::OnceLock;

use asterion_abi::{Lines, Place};
use asterion_runtime_objects::objects;

/// The table, and the address that its addresses start at.
struct Code {
    lines: Lines<'static>,
    image: u64,
}

static CODE: OnceLock<Code> = OnceLock::new();

/// Hands over the table of a program that can make a profile and whose image starts at the address
/// `image`, and takes samples of its objects from now on.
pub fn install(table: &'static [u8], image: u64) {
    if let Some(lines) = Lines::read(table) {
        CODE.get_or_init(|| Code { lines, image });
        objects::sample();
    }
}

/// The places of the call that comes back to an address, from the innermost function that was copied there to the one
/// that the code belongs to.
pub(crate) fn places(after: u64) -> Vec<Place<'static>> {
    let Some(code) = CODE.get() else {
        return Vec::new();
    };
    let offset = after.checked_sub(code.image);
    let offset = offset.and_then(|offset| u32::try_from(offset).ok());
    let mut next = offset.and_then(|offset| code.lines.before(offset));
    let mut found = Vec::new();
    while let Some(place) = next.and_then(|position| code.lines.place(position)) {
        found.push(place);
        next = place.inside;
    }
    found
}
