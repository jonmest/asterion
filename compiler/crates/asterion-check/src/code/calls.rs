//! Calls of functions, closures, and constructors (section 3 of the expressions chapter).

mod arguments;
mod callables;
mod compared;
mod defaults;
mod forgotten;
mod owners;
mod unfinished;
mod written;

pub(crate) use callables::{Call, Callable, count};
pub(crate) use forgotten::Used;
