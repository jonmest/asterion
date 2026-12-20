//! The file system (PRG-13). An open file has a number, which is never used again, so that a
//! closed file is always noticed. The work of the system runs on the threads of the reactor for
//! work that blocks, so other tasks run meanwhile.

mod open;
mod paths;
mod problems;

pub(crate) use open::{close, open, read, read_line, seek, write};
pub(crate) use paths::{create_folder, info, list, remove, rename};
