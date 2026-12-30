//! The functions of an implementation and those of the trait (TYP-19).

mod compared;
mod of_self;
mod pairs;

pub use pairs::needs;
pub(crate) use pairs::{
    check, is_in_broken_implementation, is_row, self_type, takes_self, target, trait_function,
    written_in,
};
