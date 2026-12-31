//! What a test asks about the types whose values have something in them that is closed as soon as nobody has it any more
//! (decision 0121).

use asterion_abi::{LibraryType, Native};
use asterion_core::Program;
use asterion_span::{FileId, ItemId, UnorderedSet};

use crate::context::Context;
use crate::problem::Problem;

/// The types of the standard library whose values the runtime library makes as objects of its own. A test asks for each
/// whether [`closing_types`] has it.
pub fn native_types() -> impl Iterator<Item = LibraryType> {
    let all = Native::ALL.iter();
    all.flat_map(|native| native.types()).copied()
}

/// The types that a program declares, and those of the library that it can see, whose values have something in them that
/// is closed as soon as nobody has it any more. A test compares them with what the runtime library makes.
///
/// # Errors
/// If Core is not as the compiler should have made it.
pub fn closing_types(
    core: &Program,
    standard: &UnorderedSet<FileId>,
) -> Result<Vec<ItemId>, Problem> {
    let context = Context::new(core, standard)?;
    let types = core.declared.types.iter().map(|ty| ty.id);
    Ok(types.filter(|id| context.closes_in(*id)).collect())
}
