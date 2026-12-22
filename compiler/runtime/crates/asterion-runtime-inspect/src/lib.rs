//! Looking into a running program (decision 0045): what every task does (PRG-55), where the
//! processor time goes (PRG-56), and which objects live (PRG-57), with a few numbers of the runtime
//! library.

#![forbid(unsafe_code)]

mod code;
mod memory;
mod numbers;
mod processor;
mod profile;
mod tasks;

pub use code::install;
pub use memory::memory;
pub use numbers::{Pool, numbers};
pub use processor::processor;
pub use tasks::{tasks, written_in_test as text_of_test, written_now as text_of_tasks};
