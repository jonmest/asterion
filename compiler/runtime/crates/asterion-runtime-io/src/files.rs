//! The file system (PRG-13, PRG-53). An open file has a number (`handles.rs`), so that a closed file is
//! always noticed. The work of the system runs on the threads of the reactor for work that blocks,
//! so other tasks run meanwhile.

mod moving;
mod open;
mod paths;
mod permissions;
mod problems;
mod replacing;
mod system;

pub use moving::move_to;
pub use open::{close, keep, open, read, read_line, seek, unused, write};
pub use paths::{create_folder, info, list, remove};
pub use system::{create_temporary_folder, entries, permissions, remove_all, set_permissions};
