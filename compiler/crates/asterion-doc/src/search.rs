//! Finding documentation (CMD-06).

mod find;
mod found;
mod tasks;
mod words;

pub(crate) use find::named;
pub use find::{Answer, find};
pub use found::Found;
pub(crate) use found::everything;
