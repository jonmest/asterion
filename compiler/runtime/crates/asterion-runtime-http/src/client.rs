//! The client: requests to web servers over HTTP/1.1, with TLS for `https`, whose answers are read
//! in parts (PRG-16, PRG-19).

mod requests;
mod target;
mod tls;

pub(crate) use requests::stream_of;
pub use requests::{open, send};
