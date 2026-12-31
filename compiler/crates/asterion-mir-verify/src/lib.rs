//! The check of MIR (ARC-19).

mod cells;
mod changes;
mod check;
mod made;
mod mistake;
mod owners;
mod rules;
mod state;
mod walk;

pub use check::{Stage, verify};
pub use mistake::{Mistake, Named, Owned, Place, Rule, Since, What};
