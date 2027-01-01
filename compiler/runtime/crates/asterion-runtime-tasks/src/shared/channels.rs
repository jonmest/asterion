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
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::{self, Cell, Woken};
use super::super::scopes::{Reason, State};
use super::super::{Clock, Id, World, answer, registry};

/// A channel.
pub(crate) struct Channel {
    pub(crate) id: Id,
    pub(crate) scheduler: Id,
    pub(crate) clock: Clock,
    /// Its number for the message of EFF-43.
    pub(crate) number: u64,
    pub(super) capacity: u64,
    /// The scope that it was made for.
    pub(super) scope: Id,
    /// The publisher that it is the channel of a subscriber of.
    pub(super) publisher: Option<Id>,
    inner: Mutex<Inner>,
}

/// What changes in a channel.
struct Inner {
    values: VecDeque<u64>,
    /// Whether its values are objects, which the first value sent says.
    pub(super) results: Results,
    phase: Phase,
    receivers: VecDeque<Arc<Cell>>,
    senders: VecDeque<Sender>,
    /// Whether nothing refers to the channel but its publisher.
    is_left: bool,
}

impl Inner {
    fn received(&self, value: Option<u64>) -> Received {
        let results = self.results;
        Received { value, results }
    }
}

/// A task that waits to send a value.
struct Sender {
    pub(super) cell: Arc<Cell>,
    pub(super) value: u64,
}

/// Whether a channel is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    Closed,
    /// Its scope ended, and the values in it were dropped.
    Dropped,
}

/// What a send or a receive did.
pub(crate) enum Done<T> {
    Now(T),
    /// The task waits.
    Later,
    /// It would have to wait, but no task runs that could (EFF-43).
    Stuck,
    /// The task would wait, but it was cancelled: its stop signal (EFF-36).
    Stopped(Pair),
}

/// What a receive gives.
pub(crate) struct Received {
    /// None if the channel is closed and empty.
    pub(crate) value: Option<u64>,
    /// Whether the value is an object.
    pub(crate) results: Results,
}

/// The message of the panic when a channel gets no room (EFF-23).
pub(crate) const NO_ROOM: &str = "the capacity of a channel has to be at least 1";

/// The message of the panic when code that is not a task would have to wait (EFF-43).
pub(crate) const STUCK: &str = "the program is stuck: every task waits, and nothing can wake one";

/// The message of the panic when the scope of a channel or a publisher has ended.
pub(crate) const SCOPE_ENDED: &str = "this scope has already ended: use it only while the function \
                                      that got it runs";

/// What is left to do once the channel is no longer locked: schedule the tasks that were woken,
/// and let go of values.
#[derive(Default)]
#[must_use]
pub(crate) struct Then {
    /// The first task that was woken. Mostly it is the only one, and then no list is made.
    woken: Option<Woken>,
    others: Vec<Woken>,
    released: Vec<u64>,
}

impl Then {
    /// Does it, when the table is not locked.
    pub(crate) fn finish(self) {
        if self.woken.is_none() && self.others.is_empty() && self.released.is_empty() {
            return;
        }
        let Then {
            woken,
            others,
            released,
        } = self;
        if woken.is_some() || !others.is_empty() {
            cells::schedule(woken.into_iter().chain(others));
        }
        for value in released {
            objects::release(value);
        }
    }

    /// Does it, while the table is locked.
    pub(crate) fn finish_in(self, world: &mut World) {
        if self.woken.is_some() || !self.others.is_empty() {
            cells::schedule_in(world, self.woken.into_iter().chain(self.others));
        }
        if !self.released.is_empty() {
            world.released.extend(self.released);
        }
    }

    fn wake(&mut self, cell: Arc<Cell>, value: u64) {
        self.schedule(cell.wake_owned(answer(value)));
    }

    fn schedule(&mut self, woken: Option<Woken>) {
        if self.woken.is_none() {
            self.woken = woken;
        } else {
            self.others.extend(woken);
        }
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

    /// Notes that only its publisher refers to the channel, and says whether it is open.
    fn leave(&self) -> bool {
        let mut inner = self.inner();
        inner.is_left = true;
        inner.phase == Phase::Open
    }

    pub(super) fn is_left(&self) -> bool {
        self.inner().is_left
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
    pub(crate) fn send(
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
    pub(crate) fn try_send(&self, value: u64, results: Results) -> (bool, Then) {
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
        if self.give_to_receiver(inner, value, Reference::Add, then) {
            return true;
        }
        if u64::try_from(inner.values.len()).unwrap_or(u64::MAX) < self.capacity {
            retain(value, results);
            inner.values.push_back(value);
            return true;
        }
        false
    }

    /// Hands a reference to a value to the first receiver that waits. Gives back whether there was
    /// one. A reference that is added is added before the receiver can see it: a receiver that is
    /// still on its way into the wait goes on at once, on another thread, and may let go of it.
    fn give_to_receiver(
        &self,
        inner: &mut Inner,
        value: u64,
        reference: Reference,
        then: &mut Then,
    ) -> bool {
        while let Some(receiver) = inner.receivers.pop_front() {
            let results = inner.results;
            let id = self.id;
            let (woke, woken) = receiver.wake_if_owned(|hot| {
                if !matches!(hot.state, State::Waiting(Reason::Receive(_))) {
                    return None;
                }
                if reference == Reference::Add {
                    retain(value, results);
                }
                hot.handed = id;
                Some((answer(value), results))
            });
            if woke {
                then.schedule(woken);
                return true;
            }
        }
        false
    }

    /// Takes the oldest value out of the channel, gives `None` if it is closed and empty, or notes
    /// that the task waits.
    pub(crate) fn receive(&self, task: Option<&Arc<Cell>>) -> (Done<Received>, Then) {
        let mut then = Then::default();
        let mut inner = self.inner();
        if let Some(value) = inner.values.pop_front() {
            if let Some(sender) = inner.senders.pop_front() {
                inner.values.push_back(sender.value);
                then.wake(sender.cell, 1);
            }
            return (Done::Now(inner.received(Some(value))), then);
        }
        if inner.phase != Phase::Open {
            return (Done::Now(inner.received(None)), then);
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
    pub(crate) fn close(&self) -> (bool, Then) {
        let mut then = Then::default();
        let mut inner = self.inner();
        if inner.phase != Phase::Open {
            return (false, then);
        }
        inner.phase = Phase::Closed;
        let results = inner.results;
        for receiver in inner.receivers.drain(..) {
            then.wake(receiver, 0);
        }
        for sender in inner.senders.drain(..) {
            then.let_go(sender.value, results);
            then.wake(sender.cell, 0);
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
    pub(crate) fn give_back(&self, value: u64) -> Then {
        let mut then = Then::default();
        let mut inner = self.inner();
        if inner.phase == Phase::Dropped {
            let results = inner.results;
            then.let_go(value, results);
            return then;
        }
        if !self.give_to_receiver(&mut inner, value, Reference::Taken, &mut then) {
            inner.values.push_front(value);
        }
        then
    }

    /// Takes a task that is cancelled out of the lines: a sender sends nothing.
    pub(crate) fn unhook(&self, task: &Cell) -> Then {
        let mut then = Then::default();
        let mut inner = self.inner();
        // It got what it waited for, and waits here again in deferred code.
        if task.hot().defers > 0 {
            return then;
        }
        let task = task.id;
        // Those who are cancelled together stand at the front, one after the other.
        let mut receivers = inner.receivers.iter();
        if let Some(place) = receivers.position(|receiver| receiver.id == task) {
            inner.receivers.remove(place);
        }
        let results = inner.results;
        let mut senders = inner.senders.iter();
        if let Some(place) = senders.position(|sender| sender.cell.id == task)
            && let Some(sender) = inner.senders.remove(place)
        {
            then.let_go(sender.value, results);
        }
        then
    }
}

/// Whether a value that a channel hands to a receiver needs a reference of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reference {
    /// It does: the sender keeps its own.
    Add,
    /// It brings one: a cancelled receiver gave it back.
    Taken,
}

pub(super) fn retain(value: u64, results: Results) {
    if results == Results::Objects {
        objects::retain(value);
    }
}

/// Makes a channel for a scope.
/// The caller checks that the capacity is at least 1 (`NO_ROOM`).
pub(crate) fn make(
    world: &mut World,
    scope: Id,
    capacity: u64,
    publisher: Option<Id>,
) -> Arc<Channel> {
    let Some(opened) = registry::scope(scope) else {
        failure::panic(SCOPE_ENDED)
    };
    let scheduler = opened.origin.scheduler;
    let id = registry::next();
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        failure::panic(SCOPE_ENDED)
    };
    found.channels += 1;
    let channel = Arc::new(Channel {
        id,
        scheduler,
        clock: found.clock,
        number: found.channels,
        capacity,
        scope,
        publisher,
        inner: Mutex::new(Inner {
            values: VecDeque::new(),
            results: Results::Numbers,
            phase: Phase::Open,
            receivers: VecDeque::new(),
            senders: VecDeque::new(),
            is_left: false,
        }),
    });
    world.channels.insert(id, Arc::clone(&channel));
    opened.details().channels.insert(id);
    channel
}

/// A channel for the answer to what goes into `inbox`. It is in the scope of `inbox`, so whoever waits
/// for the answer does not wait after that scope. If the scope has ended, it is `inbox` itself, which is
/// closed and empty.
pub(crate) fn answer_for(world: &mut World, inbox: &Arc<Channel>) -> Arc<Channel> {
    if registry::scope(inbox.scope).is_none() {
        return Arc::clone(inbox);
    }
    make(world, inbox.scope, 1, None)
}

/// Closes a channel. That of a subscriber leaves its publisher and its scope with that.
pub(crate) fn close(world: &mut World, channel: &Channel) {
    let (closed, then) = channel.close();
    then.finish_in(world);
    if !closed {
        return;
    }
    let Some(publisher) = channel.publisher else {
        return;
    };
    if let Some(publisher) = world.publishers.get_mut(&publisher) {
        publisher.subscribers.remove(&channel.id);
    }
    if let Some(scope) = registry::scope(channel.scope) {
        scope.details().channels.remove(&channel.id);
    }
    if channel.is_left() {
        world.channels.remove(&channel.id);
        channel.drop_values().finish_in(world);
    }
}

/// Closes a channel and drops the values in it, as the end of its scope does.
pub(crate) fn drop_channel(world: &mut World, channel: Id) {
    let Some(found) = world.channels.get(&channel).cloned() else {
        return;
    };
    close(world, &found);
    found.drop_values().finish_in(world);
}

/// The object of a channel was freed. Its scope can go on for long, and forgets the channel. That of a subscriber
/// stays with its publisher until somebody closes it, as the program sees it: nobody takes its values, so
/// `publish` closes it once it is full (EFF-48).
pub(crate) fn let_go(world: &mut World, channel: Id) {
    let subscribed = world.channels.get(&channel).filter(|found| {
        let publisher = found.publisher.as_ref();
        publisher.is_some_and(|publisher| world.publishers.contains_key(publisher))
    });
    if subscribed.is_some_and(|found| found.leave()) {
        return;
    }
    drop_channel(world, channel);
    let scope = world.channels.remove(&channel).map(|found| found.scope);
    if let Some(scope) = scope.and_then(registry::scope) {
        scope.details().channels.remove(&channel);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;

    use super::super::super::cells::{Cell, Counts, NewTask, Origin};
    use super::super::super::scopes::{Code, Reason, State};
    use super::super::super::{Clock, registry};
    use super::{Channel, Done, Inner, Phase};

    fn channel(clock: Clock, capacity: u64) -> Arc<Channel> {
        Arc::new(Channel {
            id: 1,
            scheduler: 0,
            clock,
            number: 1,
            capacity,
            scope: 0,
            publisher: None,
            inner: Mutex::new(Inner {
                values: VecDeque::new(),
                results: Results::Numbers,
                phase: Phase::Open,
                receivers: VecDeque::new(),
                senders: VecDeque::new(),
                is_left: false,
            }),
        })
    }

    fn waiting(clock: Clock, reason: Reason) -> Arc<Cell> {
        let origin = Origin {
            scheduler: 0,
            clock,
            counts: Arc::new(Counts::new(Frame::here())),
        };
        let new = NewTask {
            scope: None,
            number: 0,
            code: Code::Started,
            results: Results::Numbers,
            caught: Caught::No,
            held: false,
        };
        let task = Cell::new(registry::next(), &origin, new);
        task.hot().state = State::Waiting(reason);
        task
    }

    fn ready_answer(task: &Cell) -> (u64, u64, bool) {
        let hot = task.hot();
        (
            hot.answer.value,
            hot.answer.status,
            matches!(hot.state, State::Ready),
        )
    }

    // [EFF-23]
    #[test]
    fn a_send_wakes_a_waiting_receiver_and_gives_the_value_to_it() {
        let channel = channel(Clock::Simulated, 1);
        let receiver = waiting(Clock::Simulated, Reason::Receive(channel.id));
        channel.inner().receivers.push_back(Arc::clone(&receiver));
        let (sent, then) = channel.send(None, 7, Results::Numbers);
        assert!(matches!(sent, Done::Now(true)));
        then.finish();
        assert!(channel.inner().receivers.is_empty());
        assert_eq!(ready_answer(&receiver), (7, 0, true));
        assert_eq!(receiver.hot().handed, channel.id);
    }

    // [EFF-23]
    #[test]
    fn a_receive_wakes_a_waiting_sender_and_keeps_its_value_in_the_line() {
        let channel = channel(Clock::Simulated, 1);
        let (sent, then) = channel.send(None, 7, Results::Numbers);
        assert!(matches!(sent, Done::Now(true)));
        then.finish();
        let sender = waiting(Clock::Simulated, Reason::Send(channel.id));
        let (sent, then) = channel.send(Some(&sender), 9, Results::Numbers);
        assert!(matches!(sent, Done::Later));
        then.finish();
        let (received, then) = channel.receive(None);
        then.finish();
        let Done::Now(received) = received else {
            panic!("a value was there to receive");
        };
        assert_eq!(received.value, Some(7));
        assert_eq!(ready_answer(&sender), (1, 0, true));
        assert_eq!(channel.inner().values.pop_front(), Some(9));
    }

    // [EFF-23]
    #[test]
    fn closing_wakes_the_tasks_that_wait_for_the_channel() {
        let channel = channel(Clock::Simulated, 1);
        let receiver = waiting(Clock::Simulated, Reason::Receive(channel.id));
        channel.inner().receivers.push_back(Arc::clone(&receiver));
        let (closed, then) = channel.close();
        assert!(closed);
        then.finish();
        assert_eq!(ready_answer(&receiver), (0, 0, true));
        assert!(matches!(channel.inner().phase, Phase::Closed));

        let full = channel_with_value(Clock::Simulated);
        let sender = waiting(Clock::Simulated, Reason::Send(full.id));
        let (sent, then) = full.send(Some(&sender), 2, Results::Numbers);
        assert!(matches!(sent, Done::Later));
        then.finish();
        let (closed, then) = full.close();
        assert!(closed);
        then.finish();
        assert_eq!(ready_answer(&sender), (0, 0, true));
    }

    fn channel_with_value(clock: Clock) -> Arc<Channel> {
        let channel = channel(clock, 1);
        let (sent, then) = channel.send(None, 1, Results::Numbers);
        assert!(matches!(sent, Done::Now(true)));
        then.finish();
        channel
    }
}
