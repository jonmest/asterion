//! What happens to the values of `std/net/http` that the program did not close.

use asterion_runtime_io::handles::Handle;

use super::{answers, servers};
use crate::{streams, writers};

/// Closes what has `number`, if it is open, when the last reference to its value of `std/net/http` went:
/// a server stops, a request gets no answer, and a body is closed or broken off. Files and
/// connections are not of this crate.
pub fn unused(handle: Handle, number: u64) {
    match handle {
        Handle::Server => servers::unused(number),
        Handle::Stream => streams::unused(number),
        Handle::Asked => {
            answers::forget(number);
            streams::unused(number);
        }
        Handle::Writer => writers::unused(number),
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
