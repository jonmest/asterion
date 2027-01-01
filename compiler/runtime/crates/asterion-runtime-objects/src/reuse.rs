//! The memory of objects and of the Rust code, which is used again when it is freed.

mod aside;
mod blocks;
mod freed;
mod idle;
mod large;
mod pages;
mod slabs;
mod watched;

pub use aside::{goes_on, rests};
pub use blocks::{Allocator, allocate, free};
pub(crate) use blocks::{free_sampled, give_all_back, put, take};
pub(crate) use freed::Freed;
pub use idle::give_back_until;
