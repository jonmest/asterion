//! Hints about places where a program can stop because of a panic.

mod fix;
mod record;
mod scan;
mod table;
mod walk;
mod warned;

pub(crate) use fix::{Place, actions};
pub(crate) use walk::of;
