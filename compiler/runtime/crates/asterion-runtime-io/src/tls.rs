//! TLS for connections, with rustls. Every connection, also those of servers, agrees on its keys
//! in a way that a quantum computer cannot undo later, if the other side knows it.

mod mixed;
mod settings;
#[cfg(test)]
mod tests;

pub(crate) use settings::connect;
pub use settings::{TlsProblem, builder, of_certificate, provider, roots};
