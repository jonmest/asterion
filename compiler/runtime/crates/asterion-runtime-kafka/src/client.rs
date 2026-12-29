//! The connection of a program to the servers of Kafka: what sends its messages, and asks about topics.

mod connection;
pub(crate) mod reports;
pub(crate) mod topics;

pub(crate) use connection::{Client, Sender};
