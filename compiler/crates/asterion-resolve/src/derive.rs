//! Implementations that the compiler writes, because of `deriving (Eq, Ord, Debug)` (TYP-24), and
//! the declarations that `deriving (Remote)` writes for an effect (PRG-20).

mod arguments;
pub(crate) mod code;
mod compare;
pub(crate) mod form;
mod json;
pub(crate) mod remote;
pub(crate) mod remote_rules;
pub(crate) mod remote_short;
mod remote_streams;
mod rows;
pub(crate) mod signature;
mod text;
