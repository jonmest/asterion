//! Hints about places where a program can stop because of a panic.

mod table;
mod walk;

pub(crate) use walk::of;
