//! Connections, and what is sent over them.

use std::sync::Arc;

use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::{notices, results};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::{text, values};

use super::answers;
use super::open::{CLIENTS, CLOSED, MEMBERS, READERS};
use crate::client::Client;
use crate::messages;
use crate::settings::Settings;

/// `KafkaClient.open(servers, login, roots, within, notices)`, with microseconds.
#[must_use]
pub fn open(servers: u64, login: u64, roots: u64, within: u64, notices: u64) -> Pair {
    let settings = Settings::from_objects(servers, login, roots, within);
    let notices = notices::of(notices);
    let waited = reactor::wait_there(Work::Kafka, async move {
        Client::open(settings?, notices).await
    });
    answers::answer(waited, |client| {
        let number = CLIENTS.keep(Arc::new(client));
        results::ok_object(values::fields(0, &[number], 0))
    })
}

/// `KafkaClient.keep(client, messages)`.
#[must_use]
pub fn keep(client: u64, messages: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    let messages = messages::elements(messages);
    let records = messages.into_iter().map(messages::record).collect();
    let waited = reactor::wait_there(Work::Kafka, async move { client.send(records).await });
    answers::answer(waited, |_| results::ok_number(0))
}

/// `KafkaClient.trouble(client)`: what is wrong with the client and with all members now.
#[must_use]
pub fn trouble(client: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    let mut found = client.problems();
    found.extend(MEMBERS.list().iter().flat_map(|member| member.problems()));
    found.extend(READERS.list().iter().flat_map(|reader| reader.problems()));
    // The client and its members can miss the same server.
    found.sort();
    found.dedup();
    let texts: Vec<u64> = found.iter().map(|problem| text::new(problem)).collect();
    answers::value(values::object_array(&texts))
}

/// `KafkaClient.close(client)`.
#[must_use]
pub fn close(client: u64) -> Pair {
    let Some(client) = CLIENTS.remove(client) else {
        return failure::raised(CLOSED);
    };
    let waited = reactor::wait_there(Work::Kafka, async move { client.close().await });
    results::answer(waited, |()| 0)
}
