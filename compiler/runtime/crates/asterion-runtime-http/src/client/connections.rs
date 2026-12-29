//! Connections of the client to a server, each for one request or, with HTTP/2, for many at once.

#[cfg(feature = "tls")]
pub(crate) mod making;
pub(crate) mod opening;
#[cfg(feature = "tls")]
mod sharing;
#[cfg(feature = "tls")]
pub(crate) mod together;
