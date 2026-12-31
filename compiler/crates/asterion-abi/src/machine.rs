//! The machines that programs are built for, and what their processors need to have.

mod kinds;
mod processor;

pub use kinds::{Machine, RESULT_WORDS};
pub use processor::X64_NEEDS;
