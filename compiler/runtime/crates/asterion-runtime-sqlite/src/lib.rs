//! `SQLite` in the process of the program (PRG-70): a file or a database in memory, one connection
//! that writes and several that read, on the threads for work that blocks. What it has in common
//! with other databases is in `asterion-runtime-database`.

mod asking;
mod desk;
mod failures;
mod link;
mod migrations;
mod opening;
mod pool;
mod problems;
mod settings;
mod tables;
mod values;

pub use opening::{memory, open};
