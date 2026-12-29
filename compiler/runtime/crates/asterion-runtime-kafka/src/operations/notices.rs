//! What a person should hear of, between the client and the program.

use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::text;

use super::open::{CLIENTS, CLOSED};
use crate::messages;

/// `KafkaClient.say(client, notice)`.
#[must_use]
pub fn say(client: u64, notice: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    client.notices.say(messages::notice(notice));
    results::unit()
}

/// `KafkaClient.take_notices(client, is_taken)`.
#[must_use]
pub fn take_notices(client: u64, is_taken: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    if is_taken == 0 {
        client.notices.leave();
    } else {
        client.notices.take();
    }
    results::unit()
}

/// `KafkaClient.next_notice(client)`.
#[must_use]
pub fn next_notice(client: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    let waited = reactor::wait(Work::Kafka, async move { client.notices.next().await });
    results::answer(waited, |notice| {
        notice.map_or_else(text::none, |notice| {
            text::some_object(messages::notice_object(&notice))
        })
    })
}
