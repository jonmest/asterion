//! Readers of topics, which belong to no group.

use std::sync::Arc;

use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{text, values};

use super::answers;
use super::open::{CLIENTS, CLOSED, READERS};
use crate::reader::{Reader, Wanted};
use crate::settings::Start;

/// `KafkaClient.open_reader(client, topic, from, is_endless)`.
#[must_use]
pub fn open_reader(client: u64, topic: u64, from: u64, is_endless: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    let wanted = Wanted {
        topic: text::string(topic),
        from: Start::from_object(from),
        is_endless: is_endless != 0,
    };
    let opening = async move { Reader::open(&client, wanted).await };
    answers::answer(reactor::wait_there(Work::Kafka, opening), |reader| {
        let number = READERS.keep(Arc::new(reader));
        results::ok_object(values::fields(0, &[number], 0))
    })
}

/// `KafkaClient.next_read(reader)`.
#[must_use]
pub fn next_read(reader: u64) -> Pair {
    let Some(reader) = READERS.find(reader) else {
        return failure::raised(CLOSED);
    };
    let waited = reactor::wait(Work::Kafka, async move { reader.next().await });
    answers::answer(waited, |taken| results::ok_object(taken.object()))
}

/// `KafkaClient.close_reader(reader)`.
#[must_use]
pub fn close_reader(reader: u64) -> Pair {
    drop(READERS.remove(reader));
    results::unit()
}
