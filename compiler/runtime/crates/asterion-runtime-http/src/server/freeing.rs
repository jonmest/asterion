//! What happens to the values of `std/net/http` that the program did not close.

use asterion_runtime_io::handles::Handle;

use super::{answers, servers};
use crate::{streams, writers};

/// Closes what a `Held` of `std/net/http` has, if it is open, when the last reference to that went:
/// a server stops, a request gets no answer, and a body is closed or broken off. Files and
/// connections are not of this crate.
pub fn unused(handle: Handle, held: u64) {
    match handle {
        Handle::Server => servers::unused(held),
        Handle::Stream => streams::unused(held),
        Handle::Asked => answers::unused(held),
        Handle::Writer => writers::unused(held),
        Handle::File
        | Handle::Walk
        | Handle::Watch
        | Handle::Connection
        | Handle::Listener
        | Handle::Pool
        | Handle::Transaction
        | Handle::Rows
        | Handle::Listening
        | Handle::GrpcServer
        | Handle::GrpcCall
        | Handle::Process => {}
    }
}
