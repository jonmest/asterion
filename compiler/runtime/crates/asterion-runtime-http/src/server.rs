//! Web servers: listening, also with TLS, the requests that arrive and their bodies, the answers,
//! the request that a task of a server answers, and noticing a client that went away.

pub(crate) mod answers;
pub(crate) mod arrived;
#[cfg(feature = "tls")]
pub(crate) mod certificates;
pub(crate) mod ending;
pub(crate) mod freeing;
mod lengths;
pub(crate) mod limits;
mod open_files;
pub(crate) mod requests;
#[cfg(feature = "tls")]
pub(crate) mod secure;
#[cfg(not(feature = "tls"))]
#[path = "server/without_tls.rs"]
pub(crate) mod secure;
pub(crate) mod servers;
