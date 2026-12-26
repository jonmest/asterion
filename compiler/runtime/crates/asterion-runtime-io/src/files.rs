//! The file system (PRG-13, PRG-53). An open file, a walk, and a watch have a number
//! (`handles.rs`), so that one that is closed is always noticed. The work of the system runs on the
//! threads of the reactor for work that blocks, so other tasks run meanwhile.

mod copying;
mod facts;
mod links;
mod moving;
mod names;
mod opened;
mod paths;
mod permissions;
mod places;
mod problems;
mod replacing;
mod tree;

pub use copying::{copy_file, copy_tree};
pub use facts::{info, link_info};
pub use links::{create_hard_link, create_link, read_link, real_path};
pub use moving::move_to;
pub use names::path as path_of_text;
pub(crate) use names::{bytes as bytes_of_text, text as text_of_bytes};
pub use opened::{
    close, file_info, keep, lock, lock_now, open, position, read, read_at, read_line, replace,
    seek, set_size, sync, unlock, unused, write, write_at,
};
pub use paths::{
    change_dates, create_folder, create_temporary_folder, entries, remove, remove_all, set_owner,
    set_permissions,
};
pub use places::{folder, space};
pub use tree::{next_changes, next_entry, unused_walk, unused_watch, walk, watch};
