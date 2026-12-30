//! Calls of the form `value.function(...)`, what to say if there is no such function, and the field of
//! a record in `value.field`.

mod beside;
mod fields;
mod foreign;
pub(crate) mod found;
pub(crate) mod named_fields;
mod of_traits;
mod on_value;
mod related;
mod tags;
mod values_from;

pub(crate) use found::{MethodCall, is_function};
