//! What the thread of a member and the program share, and what the thread does.

use std::mem;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rdkafka::consumer::Consumer as _;
use rdkafka::error::{KafkaError, KafkaResult, RDKafkaErrorCode};
use tokio::sync::{Notify, oneshot};

use super::lines::{Lines, Partition};
use super::queue::Queue;
use super::watcher::{Consumer, Watcher, is_lasting};
use crate::messages::Received;
use crate::problems::Problem;
use crate::settings::{Group, Settings};

/// How long the thread of a member waits for something to happen before it looks whether the
/// membership ends.
const POLL: Duration = Duration::from_millis(100);

/// How long a partition that goes to another member waits for the message that is being handled.
const HAND_OVER: Duration = Duration::from_secs(10);

/// The number of bytes that the name of a topic can have in Kafka.
const LONGEST_NAME: usize = 249;

/// What the thread of a member and the program share.
pub(super) struct Shared {
    pub(super) state: Mutex<State>,
    /// Why no more messages come. It has a lock of its own, because `librdkafka` can report a
    /// problem while a message is taken.
    pub(super) problem: Mutex<Option<Problem>>,
    /// What `librdkafka` said last about an error.
    reason: Mutex<String>,
    /// A message came, one can be given again, or a problem did.
    pub(super) came: Notify,
    /// The handling of a message ended, or the membership does.
    pub(super) ended: Condvar,
}

pub(super) struct State {
    pub(super) lines: Lines<Queue, Received>,
    /// It is there until the membership ends, on the thread of the member.
    pub(super) consumer: Option<Arc<Consumer>>,
    is_leaving: bool,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(super) fn new() -> Shared {
        Shared {
            state: Mutex::new(State {
                lines: Lines::new(),
                consumer: None,
                is_leaving: false,
            }),
            problem: Mutex::new(None),
            reason: Mutex::new(String::new()),
            came: Notify::new(),
            ended: Condvar::new(),
        }
    }

    pub(super) fn take(&self) -> Option<Received> {
        let mut state = lock(&self.state);
        state
            .lines
            .take(|queue| queue.next(self), |message| message.place.offset)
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
        self.ended.notify_all();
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
                match consumer.poll(POLL) {
                    Some(Err(KafkaError::MessageConsumptionFatal(code))) => {
                        self.fail(Problem::of_code("", code));
                    }
                    // Every message comes in the queue of its partition. One that does not must
                    // not be left out without a word.
                    Some(Ok(_)) => self.fail(Problem::refused(
                        "a message came outside of its partition".to_owned(),
                    )),
                    // `Watcher::error` heard of any other error already.
                    None | Some(Err(_)) => {}
                }
            }
        }
        // The last use of the consumer ends here. That tells the servers what is done, leaves the
        // group, and waits for both.
        let mut state = lock(&self.state);
        state.lines = Lines::new();
        state.consumer = None;
        drop(state);
        drop(consumer);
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

    /// Begins the lines of partitions that the member got, before their first message comes.
    pub(super) fn open(self: &Arc<Shared>, partitions: Vec<Partition>) {
        let mut state = lock(&self.state);
        let Some(consumer) = state.consumer.clone() else {
            return;
        };
        for partition in partitions {
            let Some(queue) = Queue::new(&consumer, &partition, Arc::downgrade(self)) else {
                continue;
            };
            state.lines.open(partition, queue);
        }
        drop(state);
        self.came.notify_waiters();
    }

    /// Leaves partitions to another member. The messages that wait are left out, and the one that
    /// is being handled may end first, so that it does not come again.
    pub(super) fn hand_over(&self, partitions: &[Partition]) {
        let until = Instant::now() + HAND_OVER;
        let mut state = lock(&self.state);
        state.lines.close(partitions);
        while !state.is_leaving && state.lines.is_handling(partitions) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            let waited = self.ended.wait_timeout(state, left);
            (state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        }
        state.lines.let_go(partitions);
    }

    /// Forgets partitions that another member has already.
    pub(super) fn lose(&self, partitions: &[Partition]) {
        let mut state = lock(&self.state);
        state.lines.close(partitions);
        state.lines.let_go(partitions);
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
