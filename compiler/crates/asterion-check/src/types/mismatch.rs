//! What type code should have, and what to say if it has another one.

mod advice;
mod annotations;
mod imports;
mod needed;
mod repairs;
mod rounds;
mod unclear;
mod undecided;

pub(crate) use needed::{Because, FixedNumber, Want};
pub(crate) use rounds::Rounds;
pub use rounds::check_body;
