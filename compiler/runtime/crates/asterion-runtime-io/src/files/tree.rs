//! Folders with all that is in them: going through them, and watching them.

mod folder;
mod inotify;
mod snapshot;
mod walking;
mod watching;

pub(crate) use folder::{Folder, Identity, Named, is_gone};
pub(crate) use walking::text_array;
pub use walking::{next_entry, unused as unused_walk, walk};
pub use watching::{next_changes, unused as unused_watch, watch};
