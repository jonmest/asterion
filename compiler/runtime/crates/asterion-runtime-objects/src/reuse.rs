//! The memory of objects and of the Rust code, which is used again when it is freed.

mod blocks;
mod large;
mod slabs;

pub(crate) use blocks::free_sampled;
pub use blocks::{Allocator, allocate, free};
