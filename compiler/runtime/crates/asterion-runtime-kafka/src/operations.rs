//! The operations of `Kafka` (PRG-31). Each takes and gives back objects of the program, and waits
//! as every operation of the system does.

use std::sync::Arc;

use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::values;

use crate::client::Client;
use crate::member::Member;
use crate::messages::{self, Place};
use crate::open::Open;
use crate::problems::Problem;
use crate::settings::{Group, Settings};

static CLIENTS: Open<Client> = Open::new();
static MEMBERS: Open<Member> = Open::new();

const CLOSED: &str = "the connection to Kafka was closed";
const LEFT: &str = "the member has left its group";

/// The answer of an operation that can fail.
fn answer<T>(waited: Waited<Result<T, Problem>>, make: impl FnOnce(T) -> u64) -> Pair {
    results::answer(waited, |result| match result {
        Ok(value) => make(value),
        Err(problem) => problem.failure(),
    })
}

/// `Kafka.open(options)`.
#[must_use]
pub fn open(options: u64) -> Pair {
    let settings = Settings::from_object(options);
    let waited = reactor::wait_there(Work::Kafka, async move { Client::open(settings?).await });
    answer(waited, |client| {
        results::ok_object(CLIENTS.keep(Arc::new(client)))
    })
}

/// `Kafka.send(client, messages)`.
#[must_use]
pub fn send(client: u64, messages: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    let messages = messages::elements(messages);
    let records = messages.into_iter().map(messages::record).collect();
    let waited = reactor::wait_there(Work::Kafka, async move { client.send(records).await });
    answer(waited, |places| {
        let places: Vec<u64> = places.iter().map(Place::object).collect();
        results::ok_object(values::object_array(&places))
    })
}

/// `Kafka.join(client, group)`.
#[must_use]
pub fn join(client: u64, group: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    let group = Group::from_object(group);
    let waited = reactor::wait_there(
        Work::Kafka,
        async move { Member::join(&client, group).await },
    );
    answer(waited, |member| {
        results::ok_object(MEMBERS.keep(Arc::new(member)))
    })
}

/// `Kafka.next(member)`.
#[must_use]
pub fn next(member: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let waited = reactor::wait(Work::Kafka, async move { member.next().await });
    answer(waited, |given| results::ok_object(given.object()))
}

/// `Kafka.done(member, place)`.
#[must_use]
pub fn done(member: u64, place: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    member.done(&Place::from_object(place));
    results::unit()
}

/// `Kafka.leave(member)`.
#[must_use]
pub fn leave(member: u64) -> Pair {
    let Some(member) = MEMBERS.remove(member) else {
        return failure::raised(LEFT);
    };
    let waited = reactor::wait_there(Work::Kafka, async move { member.leave().await });
    results::answer(waited, |()| 0)
}

/// `Kafka.close(client)`.
#[must_use]
pub fn close(client: u64) -> Pair {
    let Some(client) = CLIENTS.remove(client) else {
        return failure::raised(CLOSED);
    };
    client.close();
    results::unit()
}
