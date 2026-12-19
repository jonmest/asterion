//! All files of a program together, and the steps that run on all of them.

mod checking;
mod declarations;
mod library;
mod lower;
mod program;
mod reuse;

pub(crate) use declarations::Resolved;
pub(crate) use library::Prepared;
pub(crate) use program::{Link, Project};
