//! Sending and reading against the server that `librdkafka` plays for tests, in the protocol of
//! Kafka, and against a real one if there is one.

mod batches;
mod certificates;
mod common;
mod ending;
mod reading;
mod real;
mod sending;
