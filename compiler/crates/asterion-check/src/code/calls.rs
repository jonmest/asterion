//! Calls of functions, closures, and constructors (section 3 of the expressions chapter).

mod arguments;
mod callables;
mod compared;
mod defaults;
mod owners;

pub(crate) use callables::{Call, Callable, count};
