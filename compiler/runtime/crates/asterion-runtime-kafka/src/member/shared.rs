//! What the thread of a member and the program share, and what the thread does.

use std::mem;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rdkafka::consumer::Consumer as _;
use rdkafka::error::{KafkaError, KafkaResult, RDKafkaErrorCode};
use rdkafka::statistics::Statistics;
use tokio::sync::{Notify, oneshot};

use super::lines::{Lines, Partition};
use super::notes::{Done, Notes};
use super::queue::Queue;
use super::stalls::Stalls;
use super::starts::Starts;
use super::watcher::{Consumer, Watcher, is_lasting};
use crate::messages::Received;
use crate::native;
use crate::problems::Problem;
use crate::settings::{Group, Settings};

/// How long the thread of a member waits for something to happen before it looks whether the
/// membership ends.
const POLL: Duration = Duration::from_millis(100);

/// How long a partition that goes to another member waits for the message that is being handled,
/// and how much longer until the servers know what is done of it.
const HAND_OVER: Duration = Duration::from_secs(10);
const TELL: Duration = Duration::from_secs(3);

/// How long a member that leaves tries to tell the servers what is done. They can refuse to hear it
/// while other members come and go.
const TELL_LAST: Duration = Duration::from_secs(8);

/// How long a member that leaves waits until its partitions are given up and it has said so.
const LEAVE_GROUP: Duration = Duration::from_secs(4);

/// The number of bytes that the name of a topic can have in Kafka.
const LONGEST_NAME: usize = 249;

/// What the thread of a member and the program share.
pub(super) struct Shared {
    /// Whether a group that is new begins with the messages that are there already.
    from_oldest: bool,
    pub(super) state: Mutex<State>,
    /// Why no more messages come. It has a lock of its own, because `librdkafka` can report a
    /// problem while a message is taken.
    pub(super) problem: Mutex<Option<Problem>>,
    /// What `librdkafka` said last about an error.
    reason: Mutex<String>,
    stalls: Mutex<Stalls>,
    /// A message came, one can be given again, or a problem did.
    pub(super) came: Notify,
}

pub(super) struct State {
    pub(super) lines: Lines<Queue, Received>,
    pub(super) notes: Notes,
    pub(super) starts: Starts,
    going: Option<Going>,
    /// It is there until the membership ends, on the thread of the member.
    pub(super) consumer: Option<Arc<Consumer>>,
    is_leaving: bool,
}

/// Partitions that go to another member as soon as what is being handled of them has ended.
struct Going {
    partitions: Vec<Partition>,
    /// When they go at the latest.
    until: Instant,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(super) fn new(group: &Group) -> Shared {
        Shared {
            from_oldest: group.from_oldest,
            state: Mutex::new(State {
                lines: Lines::new(),
                notes: Notes::new(),
                starts: Starts::new(),
                going: None,
                consumer: None,
                is_leaving: false,
            }),
            problem: Mutex::new(None),
            reason: Mutex::new(String::new()),
            stalls: Mutex::new(Stalls::new()),
            came: Notify::new(),
        }
    }

    pub(super) fn take(&self) -> Option<Received> {
        let mut state = lock(&self.state);
        if state.notes.are_late(Instant::now()) {
            return None;
        }
        state
            .lines
            .take(|queue| queue.next(self), |message| message.place.offset)
    }

    /// Fails if the messages of a partition cannot be read any further, by what `librdkafka` counted.
    pub(super) fn look_for_damage(&self, counted: &Statistics) {
        let found = lock(&self.stalls).find(counted, Instant::now());
        if let Some(partition) = found {
            let reason = "the length of its batch is damaged";
            let code = RDKafkaErrorCode::BadMessage;
            self.fail(Problem::of_damage(&partition, code, reason));
        }
    }

    pub(super) fn note_reason(&self, reason: &str) {
        reason.clone_into(&mut lock(&self.reason));
    }

    /// What `librdkafka` said last about an error, which nobody took yet.
    pub(super) fn take_reason(&self) -> String {
        mem::take(&mut lock(&self.reason))
    }

    pub(super) fn fail(&self, problem: Problem) {
        lock(&self.problem).get_or_insert(problem);
        self.came.notify_waiters();
    }

    pub(super) fn end(&self) {
        lock(&self.state).is_leaving = true;
    }

    /// Runs the membership, on its own thread, until `end`.
    pub(super) fn live(
        self: Arc<Shared>,
        settings: &Settings,
        group: &Group,
        joined: oneshot::Sender<Result<(), Problem>>,
    ) {
        let consumer = match self.start(settings, group) {
            Ok(consumer) => consumer,
            Err(problem) => return drop(joined.send(Err(problem))),
        };
        if joined.send(Ok(())).is_ok() {
            while !lock(&self.state).is_leaving {
                self.turn(&consumer);
            }
            let until = Instant::now() + TELL_LAST;
            while !lock(&self.state).is_settled() && Instant::now() < until {
                self.turn(&consumer);
            }
            // The end of the consumer alone does not leave a group that gave it no partition, and
            // the other members would wait until its silence is over. The end of its topics does.
            consumer.unsubscribe();
            let until = Instant::now() + LEAVE_GROUP;
            while native::is_in_group(&consumer) && Instant::now() < until {
                self.turn(&consumer);
            }
        }
        // The last use of the consumer ends here. That waits until the servers heard that it left.
        let mut state = lock(&self.state);
        state.lines = Lines::new();
        state.consumer = None;
        drop(state);
        drop(consumer);
    }

    /// Hears what happened, and does what follows from it.
    fn turn(self: &Arc<Shared>, consumer: &Consumer) {
        match consumer.poll(POLL) {
            Some(Err(KafkaError::MessageConsumptionFatal(code))) => {
                self.fail(Problem::of_code("", code));
            }
            // Every message comes in the queue of its partition. One that does not must not be left
            // out without a word.
            Some(Ok(_)) => self.fail(Problem::refused(
                "a message came outside of its partition".to_owned(),
            )),
            // `Watcher::error` heard of any other error already.
            None | Some(Err(_)) => {}
        }
        self.settle(consumer);
        self.tell(consumer);
        self.let_go(consumer);
    }

    /// Tells the servers what is done, if it is time. The answer comes to `heard`.
    ///
    /// `librdkafka` would do this on its own, but not while the partitions are shared out again,
    /// which can take many seconds.
    fn tell(&self, consumer: &Consumer) {
        let notes = lock(&self.state).notes.send(Instant::now());
        if notes.is_empty() {
            return;
        }
        if !native::tell(consumer, &notes) {
            self.heard(&[]);
        }
    }

    /// Notes what the servers know now. It is nothing if they refused to hear it.
    pub(super) fn heard(&self, told: &[Done]) {
        lock(&self.state).notes.answered(told);
        self.came.notify_waiters();
    }

    /// Asks for the topics of the group, and joins it.
    fn start(
        self: &Arc<Shared>,
        settings: &Settings,
        group: &Group,
    ) -> Result<Arc<Consumer>, Problem> {
        let watcher = Watcher {
            shared: Arc::clone(self),
            topics: group.topics.clone(),
        };
        let consumer: KafkaResult<Consumer> = settings.member(group).create_with_context(watcher);
        let consumer = Arc::new(consumer.map_err(|error| Problem::of(&error))?);
        for topic in &group.topics {
            check(&consumer, topic, settings.limit)?;
        }
        lock(&self.state).consumer = Some(Arc::clone(&consumer));
        let topics: Vec<&str> = group.topics.iter().map(String::as_str).collect();
        let subscribed = consumer.subscribe(&topics);
        subscribed.map_err(|error| Problem::of(&error))?;
        Ok(consumer)
    }

    /// Takes partitions that the group gave the member.
    pub(super) fn assigned(self: &Arc<Shared>, consumer: &Consumer, partitions: Vec<Partition>) {
        if self.from_oldest {
            self.read(consumer, &partitions);
            return;
        }
        lock(&self.state).starts.add(partitions, Instant::now());
        // The group has to hear that the member took them, also before it reads them.
        self.read(consumer, &[]);
    }

    /// Reads partitions from the places that the servers know, or else from their first messages.
    pub(super) fn read(self: &Arc<Shared>, consumer: &Consumer, partitions: &[Partition]) {
        let mut state = lock(&self.state);
        // Their lines begin before their first message can come.
        if let Some(consumer) = state.consumer.clone() {
            for partition in partitions {
                let queue = Queue::new(&consumer, partition, Arc::downgrade(self));
                if let Some(queue) = queue {
                    state.lines.open(partition.clone(), queue);
                }
            }
        }
        drop(state);
        // It fails only if the member has them already.
        drop(consumer.incremental_assign(&native::list(partitions)));
        self.came.notify_waiters();
    }

    /// Gives no more messages of partitions that go to another member. They go when the message that
    /// is being handled has ended and the servers know it, so that it does not come again.
    pub(super) fn close(&self, consumer: &Consumer, partitions: Vec<Partition>) {
        let mut state = lock(&self.state);
        state.lines.close(&partitions);
        state.going = Some(Going {
            partitions,
            until: Instant::now() + HAND_OVER,
        });
        let has_ended = state.consumer.is_none();
        drop(state);
        // Nothing comes after the end of the membership that could do it later.
        if has_ended {
            self.let_go(consumer);
        }
    }

    /// Lets partitions go to another member, if there are some and nothing holds them any more.
    fn let_go(&self, consumer: &Consumer) {
        let mut state = lock(&self.state);
        // Another member has them already.
        let are_lost = consumer.assignment_lost();
        if !are_lost && state.holds_on(Instant::now()) {
            return;
        }
        let Some(Going { partitions, .. }) = state.going.take() else {
            return;
        };
        state.lines.let_go(&partitions);
        state.notes.forget(&partitions);
        let forgotten = state.starts.forget(&partitions);
        state.notes.forget_topics(&forgotten.topics);
        drop(state);
        let read = partitions.into_iter();
        let read = read.filter(|partition| !forgotten.unread.contains(partition));
        let read: Vec<Partition> = read.collect();
        // It fails only if they have gone already.
        drop(consumer.incremental_unassign(&native::list(&read)));
    }
}

impl State {
    /// Whether the partitions that go to another member have to wait.
    fn holds_on(&self, now: Instant) -> bool {
        let Some(Going { partitions, until }) = &self.going else {
            return true;
        };
        let is_handling = !self.is_leaving && self.lines.is_handling(partitions);
        let is_untold = !self.notes.are_told_of(partitions);
        self.consumer.is_some() && (is_handling && now < *until || is_untold && now < *until + TELL)
    }

    /// Whether the servers know everything, and no partition is on its way to another member.
    fn is_settled(&self) -> bool {
        self.notes.are_told() && self.going.is_none()
    }
}

/// Checks that a topic is there, and that the program may read it.
fn check(consumer: &Consumer, topic: &str, limit: Duration) -> Result<(), Problem> {
    // `rdkafka` panics for a longer name than `librdkafka` takes.
    if topic.len() > LONGEST_NAME {
        return Err(Problem::NoTopic(topic.to_owned()));
    }
    let found = consumer.fetch_metadata(Some(topic), limit);
    let found = found.map_err(|error| Problem::about(topic, &error))?;
    // The answer is about the one topic that was asked for.
    let Some(found) = found.topics().first() else {
        return Err(Problem::NoTopic(topic.to_owned()));
    };
    match found.error().map(RDKafkaErrorCode::from) {
        Some(code) if is_lasting(code) => Err(Problem::of_code(topic, code)),
        _ => Ok(()),
    }
}
