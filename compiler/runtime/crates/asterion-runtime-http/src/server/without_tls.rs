//! What web servers have of TLS in a start program without the feature `tls`: nothing. `asterion`
//! gives a program that listens with TLS the start program with TLS.

use std::future::Ready;
use std::sync::Arc;

use tokio::net::TcpStream;

use super::arrived::Arrival;
use super::ending::finishing::Finishing;
use crate::problems::HttpProblem;
use crate::shapes::Tls;

/// The keys of a server, which there cannot be.
pub(crate) enum Keys {}

/// Why there are no keys.
pub(crate) fn keys(_: &Tls) -> Result<Keys, HttpProblem> {
    let message = "this start program has no TLS";
    Err(HttpProblem::NoAnswer(message.into()))
}

/// Never called, as there are no keys.
pub(crate) fn serve(
    keys: &Arc<Keys>,
    _: TcpStream,
    _: Arc<str>,
    _: Arc<Arrival>,
    _: Arc<Finishing>,
) -> Ready<()> {
    match **keys {}
}
