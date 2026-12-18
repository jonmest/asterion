//! Types and effect rows as they are written, with their names resolved.

mod copy;
mod effect_names;
mod rows;
mod written;

pub use copy::{Target, copy_effect, copy_row, copy_type};
pub use effect_names::{EffectNames, stands_for_itself};

pub use written::{EffectRef, FunctionType, Mode, ParamId, Row, TypeId, TypeRef};
pub(crate) use written::{Owner, modes, words};
