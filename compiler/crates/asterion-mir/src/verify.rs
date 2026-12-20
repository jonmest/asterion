//! The check of MIR (ARC-19).

mod check;
mod mistake;
mod state;
pub(crate) mod structure;
mod walk;

pub use check::{Stage, verify};
pub use mistake::{Mistake, Named, Owned, Place, Since, What};
