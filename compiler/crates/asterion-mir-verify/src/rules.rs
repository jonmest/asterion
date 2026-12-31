//! The rules that each have a walk of their own through a function, apart from who owns each reference.

pub(crate) mod emptied;
pub(crate) mod handlers;
pub(crate) mod kept;
pub(crate) mod marks;
pub(crate) mod numbers;
pub(crate) mod passed;
mod reached;
pub(crate) mod stops;
pub(crate) mod structure;
pub(crate) mod words;
