//! The code of derived `Encode` and `Decode` of `std/encoding`, and of what else is written and read in the
//! same way.

mod choices;
mod direct;
mod reading;
mod shapes;
mod values;
mod writing;

pub(crate) use values::{Json, Tree};
