//! Lowers the code of a function: expressions, calls, closures, and arrays.

pub(crate) mod arrays;
pub(crate) mod calls;
pub(crate) mod children;
pub(crate) mod closures;
pub(crate) mod constants;
pub(crate) mod expressions;
pub(crate) mod flat;
pub(crate) mod function;
pub(crate) mod maps;
pub(crate) mod names;
pub(crate) mod places;
mod prologue;
pub(crate) mod rounds;
