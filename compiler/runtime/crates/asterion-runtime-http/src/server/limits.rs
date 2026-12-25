//! What ends a connection that takes too long: one without a request, one whose client sends or takes nothing, and which
//! requests are open meanwhile.

pub(crate) mod busy;
pub(crate) mod full;
#[cfg(feature = "tls")]
pub(crate) mod idle;
pub(crate) mod patience;
