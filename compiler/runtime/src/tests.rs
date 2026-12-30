//! The tests of a program, each in a process of its own, so that a test that panics ends only itself.

mod results;
mod running;

pub(crate) use results::run;
pub(crate) use running::{note, remark};
