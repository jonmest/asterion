//! Finds out the types of all code, and reports code whose types do not fit (TYP-15).

mod calls;
mod checked;
mod checker;
mod closures;
mod constructors;
mod context;
mod coverage;
mod display;
mod expressions;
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
pub use context::Context;
pub use types::{Ty, TyId, Types};
pub use unify::VariableId;
