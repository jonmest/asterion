//! What `deriving` can write, and how it looks from outside.

mod derivable;
mod implementation;
mod several;

pub(crate) use derivable::{Derivable, DerivedFunction, parameters};
pub(crate) use implementation::{declared_in, derivable, home, in_library, in_prelude, signature};
pub use several::AfterDeriving;
