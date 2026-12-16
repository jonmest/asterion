//! Finds out the types of all code, and reports code whose types do not fit (TYP-15).
//!
//! 1. [`check_signature`] checks the types that a declaration mentions.
//! 2. [`check_body`] checks its code. It needs only the signatures of other declarations, so a
//!    change inside of a function never affects others (PAT-02).
//! 3. [`endless_types`] finds types and functions that would need endlessly many types.
//! 4. [`circular_values`] finds top-level values that need themselves.

mod calls;
mod checked;
mod checker;
mod circles;
mod closures;
mod constructors;
mod context;
mod coverage;
mod declaration;
mod display;
mod expressions;
mod growth;
mod limits;
mod literals;
mod methods;
mod mismatch;
mod operators;
mod patterns;
mod records;
mod types;
mod unify;
mod usefulness;
mod written;

pub use checked::{Checked, Creator, Use};
pub use checker::check_body;
pub use circles::circular_values;
pub use context::Context;
pub use declaration::check_signature;
pub use growth::endless_types;
pub use types::{Ty, TyId, Types};
pub use unify::VariableId;
