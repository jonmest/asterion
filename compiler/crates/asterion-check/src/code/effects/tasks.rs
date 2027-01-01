//! Handlers that tasks running at the same time can share (EFF-32, EFF-33).

mod alone;
mod check;
mod shared;
pub(crate) mod tree;

pub(crate) use check::HandledCode;
pub use tree::parts;
