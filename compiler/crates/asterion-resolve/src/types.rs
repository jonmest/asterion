//! Types and effect rows as they are written, with their names resolved.

mod rows;
mod written;

pub use written::{EffectRef, FunctionType, Mode, ParamId, Row, TypeId, TypeRef};
pub(crate) use written::{Owner, modes, words};
