//! Connections: as hyper uses those of Tokio, and as a program uses one that goes on in another
//! protocol.

mod connections;
mod lasting;
pub(crate) mod upgraded;

pub(crate) use connections::Io;
pub(crate) use lasting::Lasting;
