//! What the client has of TLS in a start program without the feature `tls`: nothing, so that the
//! start program of a program that sends no requests is a third of the size. `asterion` gives a
//! program that sends requests the start program with TLS.

use std::convert::Infallible;

use crate::problems::HttpProblem;

/// Why there are no settings of TLS.
pub(super) fn config() -> Result<Infallible, HttpProblem> {
    let message = "no answer came (this start program has no TLS)";
    Err(HttpProblem::NoAnswer(message.into()))
}
