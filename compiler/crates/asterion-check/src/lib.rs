//! Finds out the types of all code, and reports code whose types do not fit (TYP-15).
//!
//! 1. [`check_signature`] checks the types that a declaration mentions.
//! 2. [`check_body`] checks its code. It needs only the signatures of other declarations, so a
//!    change inside of a function never affects others (PAT-02).
//! 3. [`endless_types`] finds types and functions that would need endlessly many types.
//! 4. [`circular_values`] finds top-level values that need themselves.
//! 5. [`check_main`] checks that the program can start.

mod checked;
mod checker;
mod code;
mod context;
mod declaration;
mod found;
mod matches;
mod modes;
mod program;
mod traits;
mod types;

pub use checked::{
    Checked, ClauseFixing, ClauseTypes, ConstantUse, Creator, Defaulted, Evidence, Failure,
    Performed, Placed, Unfinished, Use,
};
pub use code::effects::generics::needs_of_clauses;
pub use code::effects::tasks::parts;
pub use context::Context;
pub use declaration::{Effects, check_signature, effects};
pub use program::circles::circular_values;
pub use program::declared::{
    DeclaredKind, DeclaredTypes, FieldType, FunctionType, OperationType, VariantType,
    declared_types,
};
pub use program::fixings::{Fixing, Fixings, fixings};
pub use program::foreign::{ForeignShapes, shapes_of_foreign};
pub use program::growth::endless_types;
pub use program::links::{Called, called};
pub use program::shapes::{FieldShape, FunctionShape, Shape, VariantShape, Variants};
pub use program::start::{Failures, check_main, main_function, system_effects_of_main};
pub use traits::contents::{Chosen, Contents, Part, Required, Source, contents};
pub use traits::functions::needs;
pub use traits::implementations::Implementations;
pub use traits::search::{Need, path};
pub use types::display::type_text;
pub use types::mismatch::check_body;
pub use types::ty::{Associated, Function, Row, Ty, TyId, Types};
pub use types::unify::VariableId;
