//! Closures (section 7 of the expressions chapter), also those that are written as a block after a
//! call or as the code after `with`.

mod blocks;
mod checked;
mod gaps;
mod later;

pub(crate) use blocks::last_argument_note;
pub(crate) use gaps::Held;
pub(crate) use later::Later;
