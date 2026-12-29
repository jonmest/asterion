//! What a name may stand for that is not there: a declaration of another module.

mod functions;
mod missing;

pub(crate) use missing::{Advice, Missing, Place, Role, outermost};
pub use missing::{importable_paths, usable_modules};
