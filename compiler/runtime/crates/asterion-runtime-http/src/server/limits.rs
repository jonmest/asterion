//! What ends a connection that takes too long: one without a request, one whose client sends or takes nothing, and which
//! requests are open meanwhile.

pub(crate) mod busy;
#[cfg(feature = "tls")]
pub(crate) mod idle;
pub(crate) mod patience;
pub(crate) mod unread;
#[cfg(feature = "tls")]
pub(crate) mod untaken;
