//! The code of derived `Encode` and `Decode` of `std/json`, and of what else is written and read in the
//! same way.

mod choices;
mod shapes;
mod values;

pub(crate) use values::{Json, Tree};
