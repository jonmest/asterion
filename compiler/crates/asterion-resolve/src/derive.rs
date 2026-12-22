//! Implementations that the compiler writes, because of `deriving (Eq, Ord, Debug)` (TYP-24), and
//! the declarations that `deriving (Remote)` writes for an effect (PRG-20).

mod arbitrary;
mod arguments;
pub(crate) mod code;
mod compare;
pub(crate) mod declarations;
pub(crate) mod form;
mod functions;
mod json;
pub(crate) mod remote;
mod rows;
pub(crate) mod signature;
mod text;
