//! Types and effect rows as they are written, with their names resolved.

mod copy;
mod effect_names;
mod failed;
mod left_out;
mod literal;
mod missing;
pub(crate) mod outside;
mod rows;
pub(crate) mod styles;
mod trait_names;
pub(crate) mod variants;
mod written;

pub use copy::{Target, copy_effect, copy_row, copy_type};
pub use effect_names::{EffectNames, stands_for_itself};

pub use left_out::{MAIN, PUBLIC_MAIN};
pub(crate) use literal::of_constant;
pub(crate) use missing::of_result;
pub use outside::NameStyle;
pub use trait_names::{Declared, TraitNames};
pub use written::{EffectRef, FunctionType, Mode, ParamId, Row, TypeId, TypeRef};
pub(crate) use written::{Owner, modes, words};
