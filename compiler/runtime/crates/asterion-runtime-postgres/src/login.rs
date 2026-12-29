//! From an address to a connection that is ready: the network, encryption, and the password.

mod certificate;
mod opening;
mod password;
mod stream;
mod tls;

pub(crate) use opening::{Unopened, open, stop};
pub(crate) use stream::Stream;
