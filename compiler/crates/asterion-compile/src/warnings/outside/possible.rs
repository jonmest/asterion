//! Which whole numbers a value can be, by its type, by the comparisons on the way to a place in the
//! code, and by how it was calculated (TYP-65).

mod calculation;
mod comparison;
mod facts;
mod numbers;
mod values;

pub(crate) use calculation::Operation;
pub(crate) use comparison::{Comparison, Turned, With};
pub(crate) use facts::{Condition, Facts, Known, Limit};
pub(crate) use numbers::Numbers;
pub(crate) use values::{NumberId, Seen, Values};
