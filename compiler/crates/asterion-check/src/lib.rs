//! Finds out the types of all code, and reports code whose types do not fit (TYP-15).

mod checked;
mod context;
mod display;
mod limits;
mod types;
mod unify;

pub use checked::{Checked, Creator, Use};
pub use context::Context;
pub use types::{Ty, TyId, Types};
pub use unify::VariableId;
