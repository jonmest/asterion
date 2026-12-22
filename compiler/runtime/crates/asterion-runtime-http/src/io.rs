//! Connections: as hyper uses those of Tokio, and as a program uses one that goes on in another
//! protocol.

mod connections;
pub(crate) mod upgraded;

pub(crate) use connections::Io;
