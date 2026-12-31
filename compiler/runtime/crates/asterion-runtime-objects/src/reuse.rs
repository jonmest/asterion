//! The memory of objects and of the Rust code, which is used again when it is freed.

mod blocks;
mod freed;
mod large;
mod slabs;
mod watched;

pub use blocks::{Allocator, allocate, free};
pub(crate) use blocks::{free_sampled, give_all_back, put, take};
pub(crate) use freed::Freed;
