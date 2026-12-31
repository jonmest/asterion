//! The check of MIR (ARC-19).

mod cells;
mod changes;
mod check;
mod handlers;
mod made;
mod marks;
mod mistake;
mod numbers;
mod owners;
mod passed;
mod reached;
mod state;
mod structure;
mod walk;

pub use check::{Stage, verify};
pub use mistake::{Mistake, Named, Owned, Place, Rule, Since, What};
