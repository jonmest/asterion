//! The changes of arrays that the compiler cannot make in place, and why (EXP-07).

pub(crate) mod added;
pub(crate) mod found;
pub(crate) mod natively;
pub(crate) mod reasons;
mod recursive;

pub use found::{Around, Holds, Reason, Refusal, Repeat};
pub use natively::Natively;
