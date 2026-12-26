//! Calls of the client, on connections that calls to the same server share.

mod connections;
mod opening;

pub(crate) use connections::Place;
pub(crate) use opening::{Asked, open};
