//! The small passes, each of which gives the others something to do.

pub(crate) mod first;
mod groups;
mod known;
pub(crate) mod made;
mod masks;
mod place;
pub(crate) mod raw;
pub(crate) mod run;
mod scalars;
pub(crate) mod simpler;
mod thread;
mod tidy;
mod unused;
mod words;
