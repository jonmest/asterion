//! Handlers that tasks running at the same time can share (EFF-32, EFF-33).

mod check;
mod shared;
mod tree;

pub(crate) use check::HandledCode;
