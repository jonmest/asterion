//! Reading a topic without a group (PRG-231): every message that is there, and perhaps those that come
//! later. Nobody notes how far it is.
//!
//! A reader has a thread of its own, which takes the messages from `librdkafka` and keeps some for the
//! program.

mod ends;
mod reading;
mod steps;

pub(crate) use reading::{Reader, Wanted};
