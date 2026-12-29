//! What a value of the runtime library lets go of when its last reference goes: a file, a
//! connection, or a server that the program did not close is closed, and a task, a lock, or a
//! channel ends.

use asterion_runtime_http as http;
use asterion_runtime_io as io;
use asterion_runtime_io::files;
use asterion_runtime_io::handles::{self, Handle};
use asterion_runtime_io::machine::crypto;
use asterion_runtime_tasks as tasks;

/// Called for each value of the runtime library that is freed.
pub(crate) fn freed(object: u64) {
    let Some((handle, number)) = handles::freed(object) else {
        #[cfg(feature = "full")]
        if asterion_runtime_compress::freed(object) {
            return;
        }
        if !crypto::freed(object) {
            tasks::freed(object);
        }
        return;
    };
    match handle {
        Handle::File => files::unused(number),
        Handle::Walk => files::unused_walk(number),
        Handle::Watch => files::unused_watch(number),
        Handle::Connection => io::net_unused_connection(number),
        Handle::Listener => io::net_unused_listener(number),
        Handle::Process => io::process_unused(number),
        Handle::Server | Handle::Stream | Handle::Asked | Handle::Writer => {
            http::unused(handle, number);
        }
        Handle::Pool | Handle::Transaction | Handle::Rows => {
            #[cfg(feature = "full")]
            asterion_runtime_database::unused(handle, number);
        }
        Handle::Listening => {
            #[cfg(feature = "full")]
            asterion_runtime_postgres::unused(number);
        }
        Handle::GrpcServer | Handle::GrpcCall => {
            #[cfg(feature = "full")]
            asterion_runtime_grpc::unused(handle, number);
        }
    }
    handles::let_go(handle, number);
}
