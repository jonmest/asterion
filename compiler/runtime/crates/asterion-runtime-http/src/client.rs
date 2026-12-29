//! The client: requests to web servers, whose answers are read in parts (PRG-16, PRG-19): over
//! HTTP/1.1, and for `https` over TLS, with HTTP/2 when the server offers it. Connections are kept
//! between requests, and answers that point elsewhere are followed.

mod connections;
mod decoding;
mod limit;
mod pool;
mod proxies;
mod redirects;
#[cfg(feature = "tls")]
mod refusals;
mod requests;
#[cfg(feature = "tls")]
pub mod shared;
mod target;
#[cfg(feature = "tls")]
mod tls;
#[cfg(not(feature = "tls"))]
#[path = "client/without_tls.rs"]
mod tls;

pub(crate) use connections::opening::Leaving;
pub(crate) use decoding::AnswerBody;
pub(crate) use limit::Limit;
pub use pool::close_all;
pub(crate) use requests::stream_of;
pub use requests::{ask, begin};
