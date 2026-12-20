//! Channels, which tasks send each other values through (EFF-23), and publishers, which hand each
//! value to the channels of their subscribers (EFF-48).
//!
//! Values wait in a channel, and tasks wait in its lines in the order in which they came. A value
//! goes straight to a receiver that waits; if that receiver is cancelled before it runs again, the
//! value goes back to the front of the channel.

use std::collections::VecDeque;

use super::scheduler::Place;
use super::scopes::{self, Reason};
use super::{Id, World, answer};
use crate::fibers::Results;
use crate::{failure, objects};

/// A channel.
pub(super) struct Channel {
    pub(super) scheduler: Id,
    /// Its number for the message of EFF-43.
    pub(super) number: u64,
    capacity: u64,
    values: VecDeque<u64>,
    /// Whether its values are objects, which the first value sent says.
    results: Results,
    phase: Phase,
    receivers: VecDeque<Id>,
    senders: VecDeque<Sender>,
    /// The publisher that it is the channel of a subscriber of.
    publisher: Option<Id>,
}

/// A task that waits to send a value.
struct Sender {
    task: Id,
    value: u64,
}

/// Whether a channel is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    Closed,
    /// Its scope ended, and the values in it were dropped.
    Dropped,
}

/// A publisher.
pub(super) struct Publisher {
    scope: Id,
    /// The channels of its subscribers, in the order in which they subscribed.
    subscribers: Vec<Id>,
}

/// What a send or a receive did.
pub(super) enum Done<T> {
    Now(T),
    /// The task waits.
    Later,
    /// It would have to wait, but no task runs that could (EFF-43).
    Stuck,
}

/// The message of the panic when a channel gets no room (EFF-23).
pub(super) const NO_ROOM: &str = "a channel needs room for at least one value";

/// The message of the panic when code that is not a task would have to wait (EFF-43).
pub(super) const STUCK: &str =
    "the program cannot go on: every task waits, and nothing can wake one";

/// The message of the panic when the scope of a publisher has ended.
pub(super) const SCOPE_ENDED: &str = "the scope has already ended";

/// Makes a channel for a scope.
/// The caller checks that the capacity is at least 1 (`NO_ROOM`).
pub(super) fn make(world: &mut World, scope: Id, capacity: u64, publisher: Option<Id>) -> Id {
    let Some(found) = world.scopes.get(&scope) else {
        failure::panic("the scope has already ended")
    };
    let scheduler = found.scheduler;
    let id = world.next();
    let number = world.schedulers.get_mut(&scheduler).map_or(0, |found| {
        found.channels += 1;
        found.channels
    });
    world.channels.insert(
        id,
        Channel {
            scheduler,
            number,
            capacity,
            values: VecDeque::new(),
            results: Results::Numbers,
            phase: Phase::Open,
            receivers: VecDeque::new(),
            senders: VecDeque::new(),
            publisher,
        },
    );
    if publisher.is_none()
        && let Some(found) = world.scopes.get_mut(&scope)
    {
        found.channels.push(id);
    }
    id
}

/// Puts a value into a channel, or notes that the task waits until there is room. The channel
/// keeps its own reference to the value.
pub(super) fn send(
    world: &mut World,
    channel: Id,
    task: Option<Id>,
    value: u64,
    results: Results,
) -> Done<bool> {
    if try_send(world, channel, value, results) {
        return Done::Now(true);
    }
    let Some(found) = world.channels.get_mut(&channel) else {
        return Done::Now(false);
    };
    if found.phase != Phase::Open {
        return Done::Now(false);
    }
    let Some(task) = task else {
        return Done::Stuck;
    };
    let scheduler = found.scheduler;
    world.hand_over(scheduler, value, results);
    let Some(found) = world.channels.get_mut(&channel) else {
        return Done::Now(false);
    };
    retain(value, results);
    found.senders.push_back(Sender { task, value });
    scopes::waits(world, task, Reason::Send(channel));
    Done::Later
}

/// Puts a value into a channel if a receiver waits or there is room.
pub(super) fn try_send(world: &mut World, channel: Id, value: u64, results: Results) -> bool {
    let Some(found) = world.channels.get_mut(&channel) else {
        return false;
    };
    found.results = results;
    if found.phase != Phase::Open {
        return false;
    }
    let scheduler = found.scheduler;
    world.hand_over(scheduler, value, results);
    let Some(found) = world.channels.get_mut(&channel) else {
        return false;
    };
    if let Some(receiver) = found.receivers.pop_front() {
        retain(value, results);
        give_to(world, channel, receiver, value);
        return true;
    }
    if u64::try_from(found.values.len()).unwrap_or(u64::MAX) < found.capacity {
        retain(value, results);
        found.values.push_back(value);
        return true;
    }
    false
}

fn retain(value: u64, results: Results) {
    if results == Results::Objects {
        objects::retain(value);
    }
}

/// Hands a value to a receiver that waited, which takes it over.
fn give_to(world: &mut World, channel: Id, receiver: Id, value: u64) {
    let results = world
        .channels
        .get(&channel)
        .map_or(Results::Numbers, |found| found.results);
    if let Some(task) = world.tasks.get_mut(&receiver) {
        task.handed = Some(channel);
    }
    scopes::wake(world, receiver, answer(value), results, Place::Back);
}

/// Takes the oldest value out of a channel, gives `None` if it is closed and empty, or notes
/// that the task waits.
pub(super) fn receive(world: &mut World, channel: Id, task: Option<Id>) -> Done<Option<u64>> {
    let Some(found) = world.channels.get_mut(&channel) else {
        return Done::Now(None);
    };
    if let Some(value) = found.values.pop_front() {
        if let Some(sender) = found.senders.pop_front() {
            found.values.push_back(sender.value);
            scopes::wake(world, sender.task, answer(1), Results::Numbers, Place::Back);
        }
        return Done::Now(Some(value));
    }
    if found.phase != Phase::Open {
        return Done::Now(None);
    }
    let Some(task) = task else {
        return Done::Stuck;
    };
    found.receivers.push_back(task);
    scopes::waits(world, task, Reason::Receive(channel));
    Done::Later
}

/// Whether the values of a channel are objects.
pub(super) fn results(world: &World, channel: Id) -> Results {
    world
        .channels
        .get(&channel)
        .map_or(Results::Numbers, |found| found.results)
}

/// Closes a channel: the tasks that wait get `None`, or `Closed`.
pub(super) fn close(world: &mut World, channel: Id) {
    let Some(found) = world.channels.get_mut(&channel) else {
        return;
    };
    if found.phase != Phase::Open {
        return;
    }
    found.phase = Phase::Closed;
    let receivers: Vec<Id> = found.receivers.drain(..).collect();
    let senders: Vec<Sender> = found.senders.drain(..).collect();
    let results = found.results;
    let publisher = found.publisher;
    if let Some(publisher) = publisher.and_then(|publisher| world.publishers.get_mut(&publisher)) {
        publisher
            .subscribers
            .retain(|subscriber| *subscriber != channel);
    }
    for receiver in receivers {
        scopes::wake(world, receiver, answer(0), Results::Numbers, Place::Back);
    }
    for sender in senders {
        world.release(sender.value, results);
        scopes::wake(world, sender.task, answer(0), Results::Numbers, Place::Back);
    }
}

/// Closes a channel and drops the values in it, as the end of its scope does.
pub(super) fn drop_channel(world: &mut World, channel: Id) {
    close(world, channel);
    let Some(found) = world.channels.get_mut(&channel) else {
        return;
    };
    found.phase = Phase::Dropped;
    let values: Vec<u64> = found.values.drain(..).collect();
    let results = found.results;
    for value in values {
        world.release(value, results);
    }
}

/// The object of a channel was freed.
pub(super) fn let_go(world: &mut World, channel: Id) {
    drop_channel(world, channel);
    world.channels.remove(&channel);
}

/// A value that was handed to a receiver that was cancelled before it ran goes back.
pub(super) fn give_back(world: &mut World, channel: Id, value: u64) {
    let Some(found) = world.channels.get_mut(&channel) else {
        return;
    };
    if found.phase == Phase::Dropped {
        let results = found.results;
        world.release(value, results);
        return;
    }
    if let Some(receiver) = found.receivers.pop_front() {
        give_to(world, channel, receiver, value);
        return;
    }
    found.values.push_front(value);
}

/// Takes a sender that is cancelled out of the line: it sends nothing.
pub(super) fn unhook_sender(world: &mut World, channel: Id, task: Id) {
    let Some(found) = world.channels.get_mut(&channel) else {
        return;
    };
    let results = found.results;
    let mut kept = VecDeque::new();
    let mut dropped = Vec::new();
    for sender in found.senders.drain(..) {
        if sender.task == task {
            dropped.push(sender.value);
        } else {
            kept.push_back(sender);
        }
    }
    found.senders = kept;
    for value in dropped {
        world.release(value, results);
    }
}

/// Takes a receiver that is cancelled out of the line.
pub(super) fn unhook_receiver(world: &mut World, channel: Id, task: Id) {
    if let Some(found) = world.channels.get_mut(&channel) {
        found.receivers.retain(|receiver| *receiver != task);
    }
}

/// Makes a publisher for a scope.
pub(super) fn publisher(world: &mut World, scope: Id) -> Id {
    let id = world.next();
    let Some(found) = world.scopes.get_mut(&scope) else {
        failure::panic("the scope has already ended")
    };
    found.publishers.push(id);
    world.publishers.insert(
        id,
        Publisher {
            scope,
            subscribers: Vec::new(),
        },
    );
    id
}

/// A channel for a new subscriber of a publisher.
/// `None` if the scope of the publisher has ended (`SCOPE_ENDED`).
pub(super) fn subscribe(world: &mut World, publisher: Id, capacity: u64) -> Option<Id> {
    let found = world.publishers.get(&publisher)?;
    let channel = make(world, found.scope, capacity, Some(publisher));
    if let Some(found) = world.publishers.get_mut(&publisher) {
        found.subscribers.push(channel);
    }
    Some(channel)
}

/// Hands a value to every subscriber, and closes the channel of one that has no room.
pub(super) fn publish(world: &mut World, publisher: Id, value: u64, results: Results) {
    let subscribers = world
        .publishers
        .get(&publisher)
        .map(|found| found.subscribers.clone())
        .unwrap_or_default();
    for channel in subscribers {
        if !try_send(world, channel, value, results) {
            close(world, channel);
        }
    }
}

/// The number of subscribers whose channels are open.
pub(super) fn subscribers(world: &World, publisher: Id) -> u64 {
    let count = world
        .publishers
        .get(&publisher)
        .map_or(0, |found| found.subscribers.len());
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The scope of a publisher ended: the channels of its subscribers are dropped, and nothing can
/// subscribe any more.
pub(super) fn drop_publisher(world: &mut World, publisher: Id) {
    let Some(found) = world.publishers.remove(&publisher) else {
        return;
    };
    for channel in found.subscribers {
        drop_channel(world, channel);
    }
}

/// The object of a publisher was freed. While its scope is open, the scope still ends it.
pub(super) fn let_go_publisher(world: &mut World, publisher: Id) {
    let scope = world.publishers.get(&publisher).map(|found| found.scope);
    if scope.is_some_and(|scope| !world.scopes.contains_key(&scope)) {
        world.publishers.remove(&publisher);
    }
}
