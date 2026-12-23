//! Lowers the code of a function: expressions, calls, closures, and arrays.

pub(crate) mod arrays;
pub(crate) mod calls;
pub(crate) mod children;
pub(crate) mod closures;
pub(crate) mod expressions;
pub(crate) mod function;
mod loops;
pub(crate) mod names;
pub(crate) mod places;
pub(crate) mod rounds;
