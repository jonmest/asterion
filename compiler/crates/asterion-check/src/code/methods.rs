//! Calls of the form `value.function(...)`, and what to say if there is no such function.

mod beside;
mod foreign;
pub(crate) mod found;
mod of_traits;
mod on_value;
mod related;
mod tags;

pub(crate) use found::{MethodCall, is_function};
