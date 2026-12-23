//! Web servers: listening, also with TLS, the requests that arrive and their bodies, the answers,
//! the request that a task of a server answers, and noticing a client that went away.

pub(crate) mod answers;
pub(crate) mod arrived;
mod busy;
pub(crate) mod ending;
pub(crate) mod freeing;
#[cfg(feature = "tls")]
mod idle;
#[cfg(feature = "tls")]
pub(crate) mod keys;
#[cfg(feature = "tls")]
mod names;
mod open_files;
mod patience;
pub(crate) mod requests;
#[cfg(feature = "tls")]
pub(crate) mod secure;
#[cfg(not(feature = "tls"))]
#[path = "server/without_tls.rs"]
pub(crate) mod secure;
pub(crate) mod servers;
