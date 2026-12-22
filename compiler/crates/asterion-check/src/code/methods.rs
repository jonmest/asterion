//! Calls of the form `value.function(...)`, and what to say if there is no such function.

mod foreign;
mod found;
mod regex;
mod related;

pub(crate) use found::{MethodCall, is_function};
