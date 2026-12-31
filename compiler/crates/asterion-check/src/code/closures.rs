//! Closures (section 7 of the expressions chapter), also those that are written as a block after a
//! call or as the code after `with`.

mod blocks;
mod checked;
mod failing;
mod gaps;
mod later;
mod mutate;
mod passing_on;
mod shared;

pub(crate) use blocks::last_argument_note;
pub(crate) use gaps::Held;
pub(crate) use later::Later;
pub(crate) use shared::{Shares, Sharing};
