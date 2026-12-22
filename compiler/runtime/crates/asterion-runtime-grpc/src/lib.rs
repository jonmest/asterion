//! Calls of gRPC over HTTP/2 (PRG-75), on `h2`: servers, connections of the client that calls share,
//! and the messages of a call in both directions. What the messages are is not known here.

mod alive;
mod calls;
mod client;
mod exports;
mod frames;
mod sending;
mod server;
mod shapes;
mod status;
mod times;

pub use exports::{
    done, end, head, left, listen, next, open, receive, send, start, stop, stop_server, trail,
    unused,
};
