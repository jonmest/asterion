//! What the client has of TLS in a start program without the feature `tls`: nothing, so that the
//! start program of a program that sends no requests is a third of the size. `asterion` gives a
//! program that sends requests the start program with TLS.

use std::convert::Infallible;

use crate::problems::HttpProblem;
use crate::shapes::TlsKeys;

/// The certificate of a client, which there cannot be.
#[derive(Clone)]
pub(super) enum Identity {}

impl Identity {
    /// Never called, as there is no certificate.
    pub(super) fn number(&self) -> u64 {
        match *self {}
    }
}

/// Why there is no certificate.
pub(super) fn identity(_: &TlsKeys) -> Result<Identity, HttpProblem> {
    config(None).map(|never| match never {})
}

/// Why there are no settings of TLS.
pub(super) fn config(_: Option<&Identity>) -> Result<Infallible, HttpProblem> {
    let message = "no answer came (this start program has no TLS)";
    Err(HttpProblem::NoAnswer(message.into()))
}
