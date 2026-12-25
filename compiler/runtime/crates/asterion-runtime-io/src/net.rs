//! Network connections (PRG-17). A listener and a connection have numbers (`handles.rs`), so that
//! one that was closed is always noticed. The work runs on the threads of the reactor, so other
//! tasks run meanwhile.

mod connections;
mod listeners;
pub mod names;
mod problems;

pub use connections::{close, connect, connect_tls, read, unused as unused_connection, write};
pub use listeners::{accept, listen, stop, unused as unused_listener};
