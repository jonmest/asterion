//! What a person should hear of: entries for the log of the program (PRG-130). They have topics, places,
//! and reasons, but never a key, a value, or a password. Each is about something, such as a server or a
//! partition, so that it is said once a minute at most as long as that stays as it is.

pub(crate) mod gone;
mod servers;
mod words;

pub(crate) use servers::{End, Servers};
pub(crate) use words::seconds;
