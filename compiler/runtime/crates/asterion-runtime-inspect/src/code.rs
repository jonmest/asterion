//! The places of the code of the program, for profiles: which function and line each address belongs
//! to. The compiler puts the table into a program that can make a profile, and only there
//! (`Header::lines` of `asterion-abi`).

use std::sync::OnceLock;

use asterion_abi::{CallPlace, Calls};
use asterion_runtime_objects::objects;

/// The table, and the address that its addresses start at.
struct Code {
    places: Calls<'static>,
    image: u64,
}

static CODE: OnceLock<Code> = OnceLock::new();

/// Hands over the table of a program whose image starts at the address `image`, and takes samples
/// of its objects from now on. The table is empty in a program that cannot make a profile.
pub fn install(table: &'static [u8], image: u64) {
    if let Some(places) = Calls::read(table) {
        CODE.get_or_init(|| Code { places, image });
        objects::sample();
    }
}

/// The places of the code at `address`, from the innermost function that was copied there to the one
/// that the code belongs to.
pub(crate) fn places(address: u64) -> Vec<CallPlace<'static>> {
    let Some(code) = CODE.get() else {
        return Vec::new();
    };
    let offset = address.checked_sub(code.image);
    let offset = offset.and_then(|offset| u32::try_from(offset).ok());
    let mut next = offset.and_then(|offset| code.places.before(offset));
    let mut found = Vec::new();
    while let Some(place) = next.and_then(|position| code.places.place(position)) {
        found.push(place);
        next = place.inside;
    }
    found
}
