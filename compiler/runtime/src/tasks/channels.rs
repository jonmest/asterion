//! Channels, which tasks send each other values through (EFF-23), and publishers, which hand each
//! value to the channels of their subscribers (EFF-48).
//!
//! Values wait in a channel, and tasks wait in its lines in the order in which they came. A value
//! goes straight to a receiver that waits; if that receiver is cancelled before it runs again, the
//! value goes back to the front of the channel.
//!
//! Each channel has a lock of its own, and its object points to it, so a send or a receive does not
//! lock the table. What they change in the tasks at the other end is under the locks of those
//! tasks, which come after the lock of the channel.

use std::collections::VecDeque;
use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::cells::{self, Cell, Woken};
use super::scheduler::Place;
use super::scopes::{Reason, State};
use super::{Clock, Id, World, answer};

/// A channel.
pub(super) struct Channel {
    pub(super) id: Id,
    pub(super) scheduler: Id,
    pub(super) clock: Clock,
    /// Its number for the message of EFF-43.
    pub(super) number: u64,
    capacity: u64,
    /// The publisher that it is the channel of a subscriber of.
    publisher: Option<Id>,
    inner: Mutex<Inner>,
}

/// What changes in a channel.
struct Inner {
    values: VecDeque<u64>,
    /// Whether its values are objects, which the first value sent says.
    results: Results,
    phase: Phase,
    receivers: VecDeque<Arc<Cell>>,
    senders: VecDeque<Sender>,
}

/// A task that waits to send a value.
struct Sender {
    cell: Arc<Cell>,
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
    /// The task would wait, but it was cancelled: its stop signal (EFF-36).
    Stopped(Pair),
}

/// The message of the panic when a channel gets no room (EFF-23).
pub(super) const NO_ROOM: &str = "a channel needs room for at least one value";

/// The message of the panic when code that is not a task would have to wait (EFF-43).
pub(super) const STUCK: &str =
    "the program cannot go on: every task waits, and nothing can wake one";

/// The message of the panic when the scope of a publisher has ended.
pub(super) const SCOPE_ENDED: &str = "the scope has already ended";

/// What is left to do once the channel is no longer locked: schedule the tasks that were woken,
/// and let go of values.
#[derive(Default)]
#[must_use]
pub(super) struct Then {
    woken: Vec<Woken>,
    released: Vec<u64>,
}

impl Then {
    /// Does it, when the table is not locked.
    pub(super) fn finish(self) {
        let Then { woken, released } = self;
        cells::schedule(woken);
        for value in released {
            objects::release(value);
        }
    }

    /// Does it, while the table is locked.
    pub(super) fn finish_in(self, world: &mut World) {
        cells::schedule_in(world, self.woken);
        world.released.extend(self.released);
    }

    fn wake(&mut self, cell: &Arc<Cell>, value: u64) {
        self.woken.extend(cell.wake(answer(value)));
    }

    fn let_go(&mut self, value: u64, results: Results) {
        if results == Results::Objects {
            self.released.push(value);
        }
    }
}

impl Channel {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether its values are objects.
    pub(super) fn results(&self) -> Results {
        self.inner().results
    }

    /// Marks a value that the channel hands to another task as shared, when tasks run at the same
    /// time.
    fn hand_over(&self, value: u64, results: Results) {
        if results == Results::Objects && self.clock == Clock::Real {
            objects::share(value);
        }
    }

    /// Puts a value into the channel, or notes that the task waits until there is room. The
    /// channel keeps its own reference to the value.
    pub(super) fn send(
        &self,
        task: Option<&Arc<Cell>>,
        value: u64,
        results: Results,
    ) -> (Done<bool>, Then) {
        let mut then = Then::default();
        let mut inner = self.inner();
        if self.put(&mut inner, value, results, &mut then) {
            return (Done::Now(true), then);
        }
        if inner.phase != Phase::Open {
            return (Done::Now(false), then);
        }
        let Some(task) = task else {
            return (Done::Stuck, then);
        };
        if let Err(stop) = task.waits_unless_cancelled(Reason::Send(self.id)) {
            return (Done::Stopped(stop), then);
        }
        retain(value, results);
        inner.senders.push_back(Sender {
            cell: Arc::clone(task),
            value,
        });
        (Done::Later, then)
    }

    /// Puts a value into the channel if a receiver waits or there is room.
    pub(super) fn try_send(&self, value: u64, results: Results) -> (bool, Then) {
        let mut then = Then::default();
        let sent = self.put(&mut self.inner(), value, results, &mut then);
        (sent, then)
    }

    fn put(&self, inner: &mut Inner, value: u64, results: Results, then: &mut Then) -> bool {
        inner.results = results;
        if inner.phase != Phase::Open {
            return false;
        }
        self.hand_over(value, results);
        if self.give_to_receiver(inner, value, then) {
            retain(value, results);
            return true;
        }
        if u64::try_from(inner.values.len()).unwrap_or(u64::MAX) < self.capacity {
            retain(value, results);
            inner.values.push_back(value);
            return true;
        }
        false
    }

    /// Hands a value to the first receiver that waits, which takes it over. Gives back whether
    /// there was one.
    fn give_to_receiver(&self, inner: &mut Inner, value: u64, then: &mut Then) -> bool {
        while let Some(receiver) = inner.receivers.pop_front() {
            let mut hot = receiver.hot();
            if !matches!(hot.state, State::Waiting(Reason::Receive(_))) {
                continue;
            }
            hot.state = State::Ready;
            hot.answer = answer(value);
            hot.answer_results = inner.results;
            hot.handed = Some(self.id);
            then.woken.extend(receiver.queue(&mut hot, Place::Back));
            return true;
        }
        false
    }

    /// Takes the oldest value out of the channel, gives `None` if it is closed and empty, or notes
    /// that the task waits.
    pub(super) fn receive(&self, task: Option<&Arc<Cell>>) -> (Done<Option<u64>>, Then) {
        let mut then = Then::default();
        let mut inner = self.inner();
        if let Some(value) = inner.values.pop_front() {
            if let Some(sender) = inner.senders.pop_front() {
                inner.values.push_back(sender.value);
                then.wake(&sender.cell, 1);
            }
            return (Done::Now(Some(value)), then);
        }
        if inner.phase != Phase::Open {
            return (Done::Now(None), then);
        }
        let Some(task) = task else {
            return (Done::Stuck, then);
        };
        if let Err(stop) = task.waits_unless_cancelled(Reason::Receive(self.id)) {
            return (Done::Stopped(stop), then);
        }
        inner.receivers.push_back(Arc::clone(task));
        (Done::Later, then)
    }

    /// Closes the channel: the tasks that wait get `None`, or `Closed`. Gives back whether it was
    /// open.
    pub(super) fn close(&self) -> (bool, Then) {
        let mut then = Then::default();
        let mut inner = self.inner();
        if inner.phase != Phase::Open {
            return (false, then);
        }
        inner.phase = Phase::Closed;
        let results = inner.results;
        for receiver in inner.receivers.drain(..) {
            then.wake(&receiver, 0);
        }
        for sender in inner.senders.drain(..) {
            then.let_go(sender.value, results);
            then.wake(&sender.cell, 0);
        }
        (true, then)
    }

    /// Closes the channel and drops the values in it, as the end of its scope does.
    fn drop_values(&self) -> Then {
        let (_, mut then) = self.close();
        let mut inner = self.inner();
        inner.phase = Phase::Dropped;
        let results = inner.results;
        for value in inner.values.drain(..) {
            then.let_go(value, results);
        }
        then
    }

    /// A value that was handed to a receiver that was cancelled before it ran goes back.
    pub(super) fn give_back(&self, value: u64) -> Then {
        let mut then = Then::default();
        let mut inner = self.inner();
        if inner.phase == Phase::Dropped {
            let results = inner.results;
            then.let_go(value, results);
            return then;
        }
        if !self.give_to_receiver(&mut inner, value, &mut then) {
            inner.values.push_front(value);
        }
        then
    }

    /// Takes a task that is cancelled out of the lines: a sender sends nothing.
    pub(super) fn unhook(&self, task: Id) -> Then {
        let mut then = Then::default();
        let mut inner = self.inner();
        inner.receivers.retain(|receiver| receiver.id != task);
        let results = inner.results;
        let senders = mem::take(&mut inner.senders);
        for sender in senders {
            if sender.cell.id == task {
                then.let_go(sender.value, results);
            } else {
                inner.senders.push_back(sender);
            }
        }
        then
    }
}

fn retain(value: u64, results: Results) {
    if results == Results::Objects {
        objects::retain(value);
    }
}

/// Makes a channel for a scope.
/// The caller checks that the capacity is at least 1 (`NO_ROOM`).
pub(super) fn make(
    world: &mut World,
    scope: Id,
    capacity: u64,
    publisher: Option<Id>,
) -> Arc<Channel> {
    let Some(found) = world.scopes.get(&scope) else {
        failure::panic("the scope has already ended")
    };
    let scheduler = found.scheduler;
    let id = world.next();
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        failure::panic("the scope has already ended")
    };
    found.channels += 1;
    let channel = Arc::new(Channel {
        id,
        scheduler,
        clock: found.clock,
        number: found.channels,
        capacity,
        publisher,
        inner: Mutex::new(Inner {
            values: VecDeque::new(),
            results: Results::Numbers,
            phase: Phase::Open,
            receivers: VecDeque::new(),
            senders: VecDeque::new(),
        }),
    });
    world.channels.insert(id, Arc::clone(&channel));
    if publisher.is_none()
        && let Some(found) = world.scopes.get_mut(&scope)
    {
        found.channels.push(id);
    }
    channel
}

/// Closes a channel, and takes it away from its publisher.
pub(super) fn close(world: &mut World, channel: &Channel) {
    let (closed, then) = channel.close();
    then.finish_in(world);
    if !closed {
        return;
    }
    let publisher = channel.publisher;
    if let Some(publisher) = publisher.and_then(|publisher| world.publishers.get_mut(&publisher)) {
        publisher
            .subscribers
            .retain(|subscriber| *subscriber != channel.id);
    }
}

/// Closes a channel and drops the values in it, as the end of its scope does.
pub(super) fn drop_channel(world: &mut World, channel: Id) {
    let Some(found) = world.channels.get(&channel).cloned() else {
        return;
    };
    close(world, &found);
    found.drop_values().finish_in(world);
}

/// The object of a channel was freed.
pub(super) fn let_go(world: &mut World, channel: Id) {
    drop_channel(world, channel);
    world.channels.remove(&channel);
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
pub(super) fn subscribe(world: &mut World, publisher: Id, capacity: u64) -> Option<Arc<Channel>> {
    let found = world.publishers.get(&publisher)?;
    let channel = make(world, found.scope, capacity, Some(publisher));
    if let Some(found) = world.publishers.get_mut(&publisher) {
        found.subscribers.push(channel.id);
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
        let Some(found) = world.channels.get(&channel).cloned() else {
            continue;
        };
        let (sent, then) = found.try_send(value, results);
        then.finish_in(world);
        if !sent {
            close(world, &found);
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
