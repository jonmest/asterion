//! Makes MIR simpler before the reference counts are added (ARC-11, decision 0109): what a program makes and opens
//! at once is never made, a handler that is known is not looked up, and a call of a small function costs nothing.
//!
//! The passes are small, and each one gives the others something to do. So they go round until nothing changes.

mod fresh;
mod inline;
mod loops;
mod order;
mod passes;
mod reached;
mod rounds;
mod sites;
mod unread;
mod uses;
mod whole;

pub use passes::raw::in_place;
pub use rounds::{simplify, simplify_but};
pub use unread::Forgotten;
