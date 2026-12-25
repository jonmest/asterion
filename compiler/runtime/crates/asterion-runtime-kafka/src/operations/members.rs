//! Memberships in groups, and the messages that they get.

use std::future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use asterion_runtime_io::reactor::{self, Work};
use asterion_runtime_io::{race, results};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_panics::notes::Level;
use asterion_runtime_tasks as tasks;
use asterion_runtime_values::{text, values};
use tokio::time;

use super::answers;
use super::open::{CLIENTS, CLOSED, MEMBERS};
use crate::member::{HAND_OVER, Member};
use crate::messages::{self, Place, Received};
use crate::notices::writing;
use crate::settings::Group;

/// Whether the program was asked to stop.
static FINISHING: AtomicBool = AtomicBool::new(false);

/// How long nothing is said about a wait for messages that are in work.
const QUIET: Duration = Duration::from_millis(500);

const LEFT: &str = "the member has left its group";

/// `KafkaClient.join(client, membership)`.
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
    answers::answer(waited, |member| {
        let member = Arc::new(member);
        let number = MEMBERS.keep(Arc::clone(&member));
        // Looked at after it can be found, so that `finish` or this sees the other.
        if FINISHING.load(Ordering::SeqCst) {
            member.finish();
        }
        let made = [number, text::new(member.group())];
        results::ok_object(values::fields(0, &made, 0b10))
    })
}

/// `KafkaClient.next(member)`.
#[must_use]
pub fn next(member: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let task = tasks::running_task().unwrap_or(0);
    let waited = reactor::wait(Work::Kafka, async move { member.next(task).await });
    answers::answer(waited, |given| results::ok_object(given.object()))
}

/// `KafkaClient.next_batch(member, most, wait)`, with microseconds.
#[must_use]
pub fn next_batch(member: u64, most: u64, wait: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let task = tasks::running_task().unwrap_or(0);
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    let wait = Duration::from_micros(wait);
    let waited = reactor::wait(Work::Kafka, async move {
        member.next_batch(task, most, wait).await
    });
    answers::answer(waited, |given| results::ok_object(given.object()))
}

/// `KafkaClient.done(member, place)`, which gives back microseconds.
#[must_use]
pub fn done(member: u64, place: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let task = tasks::running_task().unwrap_or(0);
    answers::value(answers::micros(
        member.done(&Place::from_object(place), task),
    ))
}

/// `KafkaClient.again(member, messages, wait)`, with microseconds.
#[must_use]
pub fn again(member: u64, received: u64, wait: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let task = tasks::running_task().unwrap_or(0);
    let received = messages::elements(received);
    let received = received.into_iter().map(Received::from_object).collect();
    member.again(received, Duration::from_micros(wait), task);
    results::unit()
}

/// `KafkaClient.age(member, place)`, which gives back microseconds.
#[must_use]
pub fn age(member: u64, place: u64) -> Pair {
    let Some(member) = MEMBERS.find(member) else {
        return failure::raised(LEFT);
    };
    let age = member.age(&Place::from_object(place));
    answers::value(age.map_or_else(text::none, |age| {
        values::fields(0, &[answers::micros(age)], 0)
    }))
}

/// `KafkaClient.lag(client)`: tuples with the group, the topic, the partition, and how many of its
/// messages are not done.
#[must_use]
pub fn lag(_: u64) -> Pair {
    let mut found = Vec::new();
    for member in MEMBERS.list() {
        for (partition, left) in member.lag() {
            let made = [
                text::new(member.group()),
                text::new(&partition.topic),
                i64::from(partition.number).cast_unsigned(),
                left.cast_unsigned(),
            ];
            found.push(values::fields(0, &made, 0b0011));
        }
    }
    answers::value(values::object_array(&found))
}

/// `KafkaClient.changes(client)`: tuples with the group of each member and how often its partitions
/// changed.
#[must_use]
pub fn changes(_: u64) -> Pair {
    let members = MEMBERS.list();
    let made = members.iter().map(|member| {
        let made = [text::new(member.group()), member.count_changes()];
        values::fields(0, &made, 0b01)
    });
    let made: Vec<u64> = made.collect();
    answers::value(values::object_array(&made))
}

/// `KafkaClient.leave(member)`.
#[must_use]
pub fn leave(member: u64) -> Pair {
    let Some(member) = MEMBERS.remove(member) else {
        return failure::raised(LEFT);
    };
    let waited = reactor::wait_there(Work::Kafka, async move { member.leave().await });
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
    writing::line(Level::Info, line);
}
