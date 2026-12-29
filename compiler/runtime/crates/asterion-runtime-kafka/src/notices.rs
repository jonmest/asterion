//! What a person should hear of: one line each on the standard error (PRG-130).

pub(crate) mod gone;
mod said;
mod servers;
mod words;
pub(crate) mod writing;

pub(crate) use said::{Level, Notice, Notices};
pub(crate) use servers::{End, Servers};
pub(crate) use words::{messages, seconds};
