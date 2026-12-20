//! The client: requests to web servers, whose answers are read in parts (PRG-16, PRG-19): over
//! HTTP/1.1, and for `https` over TLS, with HTTP/2 when the server offers it. Connections are kept
//! between requests, and answers that point elsewhere are followed.

mod connections;
mod executor;
mod pool;
mod redirects;
mod requests;
mod target;
mod tls;

pub use pool::close_all;
pub(crate) use requests::stream_of;
pub use requests::{open, send};
