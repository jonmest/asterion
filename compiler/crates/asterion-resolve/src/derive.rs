//! Implementations that the compiler writes, because of `deriving (Eq, Ord, Debug)` (TYP-24).

pub(crate) mod code;
mod compare;
mod json;
pub(crate) mod signature;
mod text;
