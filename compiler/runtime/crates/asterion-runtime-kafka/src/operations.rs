//! The operations of `Kafka` (PRG-31). Each takes and gives back objects of the program, and waits
//! as every operation of the system does.

use std::future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::{race, results};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_tasks as tasks;
use asterion_runtime_values::{text, values};
use tokio::time;

use crate::client::Client;
use crate::member::{HAND_OVER, Member};
use crate::messages::{self, Place, Received};
use crate::notices::writing;
use crate::open::Open;
use crate::problems::Problem;
use crate::settings::{Group, Settings};

static CLIENTS: Open<Client> = Open::new();
static MEMBERS: Open<Member> = Open::new();

/// Whether the program was asked to stop.
static FINISHING: AtomicBool = AtomicBool::new(false);

/// How long nothing is said about a wait for messages that are in work.
const QUIET: Duration = Duration::from_millis(500);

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
        let member = Arc::new(member);
        let object = MEMBERS.keep(Arc::clone(&member));
        // Looked at after it can be found, so that `finish` or this sees the other.
        if FINISHING.load(Ordering::SeqCst) {
            member.finish();
        }
        results::ok_object(object)
    })
}

/// `Kafka.next(member)`.
#[must_use]
pub fn next(member: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let task = tasks::running_task().unwrap_or(0);
    let waited = reactor::wait(Work::Kafka, async move { member.next(task).await });
    answer(waited, |given| results::ok_object(given.object()))
}

/// `Kafka.done(member, place)`.
#[must_use]
pub fn done(member: u64, place: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let task = tasks::running_task().unwrap_or(0);
    member.done(&Place::from_object(place), task);
    results::unit()
}

/// `Kafka.again(member, received, wait)`, with microseconds.
#[must_use]
pub fn again(member: u64, received: u64, wait: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let wait = u64::try_from(wait.cast_signed()).unwrap_or_default();
    let task = tasks::running_task().unwrap_or(0);
    let received = Received::from_object(received);
    member.again(received, Duration::from_micros(wait), task);
    results::unit()
}

/// `Kafka.problems(client)`: what is wrong with the client and with all members now.
#[must_use]
pub fn problems(client: u64) -> Pair {
    let Some(client) = CLIENTS.find(client) else {
        return failure::raised(CLOSED);
    };
    let mut found = client.problems();
    found.extend(MEMBERS.list().iter().flat_map(|member| member.problems()));
    // The client and its members can miss the same server.
    found.sort();
    found.dedup();
    let texts: Vec<u64> = found.iter().map(|problem| text::new(problem)).collect();
    Pair {
        value: values::object_array(&texts),
        status: 0,
    }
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
    let waited = reactor::wait_there(Work::Kafka, async move { client.close().await });
    results::answer(waited, |()| 0)
}

/// The system asks the program to stop: no member begins a message any more, and those in work have
/// `HAND_OVER` to end. A member without one tells the servers what is done, and leaves its group at
/// once. What still runs then is cancelled with `main`. Gives back at once if there is no member. Called
/// on a thread that runs no tasks.
pub fn finish() {
    FINISHING.store(true, Ordering::SeqCst);
    let members = MEMBERS.list();
    for member in &members {
        member.finish();
    }
    let ending: Vec<_> = members
        .iter()
        .map(Arc::clone)
        .map(|member| reactor::tokio().spawn(async move { member.finished().await }))
        .collect();
    let ended = async {
        for member in ending {
            drop(member.await);
        }
    };
    let late = async {
        time::sleep(QUIET).await;
        say_what_is_in_work(members.iter().map(|member| member.count_in_work()).sum());
        future::pending::<()>().await;
    };
    let ended = race::either(ended, late);
    drop(reactor::tokio().block_on(async { time::timeout(HAND_OVER, ended).await }));
}

/// Says for how many messages the program waits before it stops.
fn say_what_is_in_work(count: usize) {
    let text = match count {
        0 => return,
        1 => "1 message of Kafka is still in work, and has".to_owned(),
        count => format!("{count} messages of Kafka are still in work, and have"),
    };
    let line = format!("stopping: {text} {} seconds to end", HAND_OVER.as_secs());
    writing::line(line);
}
