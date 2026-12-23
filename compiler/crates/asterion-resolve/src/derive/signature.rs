//! What `deriving` can write, and how it looks from outside.

mod derivable;
mod implementation;

pub(crate) use derivable::{Derivable, DerivedFunction, parameters, parts, uses_outside_names};
pub(crate) use implementation::{home, in_library, in_prelude, signature};
