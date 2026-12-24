//! Files that are open.

mod file;
mod locks;
mod opening;
mod reading;
mod writing;

pub use file::{close, file_info, position, seek, unused};
pub use locks::{lock, lock_now, unlock};
pub(crate) use opening::to_read;
pub use opening::{open, replace};
pub use reading::{read, read_at, read_line};
pub use writing::{keep, set_size, sync, write, write_at};
