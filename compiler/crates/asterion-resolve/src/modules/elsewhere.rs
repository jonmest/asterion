//! What a name may stand for that is not there: a declaration of another module.

mod functions;
mod left_out;
mod missing;

pub use left_out::{TraitElsewhere, trait_elsewhere};
pub(crate) use missing::{Advice, Missing, Place, Role, outermost};
pub use missing::{importable_paths, usable_modules};
