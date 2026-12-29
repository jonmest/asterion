//! The code of derived `Encode` and `Decode` of `std/encoding`, and of what else is written and read in the
//! same way.

mod choices;
mod reading;
mod shapes;
mod values;

pub(crate) use values::{Json, Tree};
