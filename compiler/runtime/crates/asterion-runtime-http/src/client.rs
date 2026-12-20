//! The client: requests to web servers, whose answers are read in parts (PRG-16, PRG-19): over
//! HTTP/1.1, and for `https` over TLS, with HTTP/2 when the server offers it.

mod executor;
mod requests;
mod target;
mod tls;

pub(crate) use requests::stream_of;
pub use requests::{open, send};
