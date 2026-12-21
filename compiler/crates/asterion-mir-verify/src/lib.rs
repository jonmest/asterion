//! The check of MIR (ARC-19).

mod changes;
mod check;
mod guards;
mod mistake;
mod owners;
mod state;
mod structure;
mod walk;

pub use check::{Stage, verify};
pub use mistake::{Mistake, Named, Owned, Place, Since, What};
