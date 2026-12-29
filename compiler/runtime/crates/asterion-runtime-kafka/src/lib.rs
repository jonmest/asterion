//! The client of Kafka on `librdkafka` (PRG-31): messages that are kept by every replica before the
//! program goes on, and members of groups, which count a message as done only when the program says
//! so.
//!
//! `librdkafka` is written in C and has threads of its own. What it does at once is called from
//! where it is needed, and what blocks its thread runs on a thread for such work, never on those of
//! the reactor.

mod blocking;
mod client;
mod member;
mod messages;
mod native;
mod notices;
mod operations;
mod problems;
mod reader;
mod settings;
#[cfg(test)]
mod tests;

pub use operations::{
    again, age, changes, close, close_reader, done, finish, join, keep, lag, leave, next,
    next_batch, next_notice, next_read, open, open_reader, say, take_notices, trouble,
};
