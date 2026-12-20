//! Network connections (PRG-17). A listener and a connection have numbers, which are never used
//! again, so that one that was closed is always noticed. The work runs on the threads of the
//! reactor, so other tasks run meanwhile.

mod connections;
mod listeners;
mod problems;

pub(crate) use connections::{close, connect, read, write};
pub(crate) use listeners::{accept, listen, stop};
