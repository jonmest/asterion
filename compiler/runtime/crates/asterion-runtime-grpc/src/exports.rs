//! What `std/net/grpc` calls.

mod answering;
mod operations;

pub use answering::{call_handler, panic_of};
pub use operations::{
    done, end, head, listen, next, open, receive, send, start, stop, stop_server, trail, unused,
};
