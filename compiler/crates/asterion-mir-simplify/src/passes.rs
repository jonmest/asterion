//! The small passes, each of which gives the others something to do.

pub(crate) mod early;
pub(crate) mod emptied;
mod groups;
mod known;
pub(crate) mod made;
mod place;
pub(crate) mod run;
mod scalars;
pub(crate) mod simpler;
mod thread;
mod tidy;
mod unused;
