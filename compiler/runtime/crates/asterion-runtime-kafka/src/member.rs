//! A member of a group: it reads the partitions that the group gives it, gives their messages to
//! the program, and tells the servers which of them are done.
//!
//! A member has a thread of its own, on which `librdkafka` calls it back when partitions come and
//! go, and which may wait there. The messages of each partition wait in a queue of `librdkafka`,
//! which asks the servers for more when few are left. The program takes them from there without
//! waiting, and hears from the threads of `librdkafka` when a queue has some again. `librdkafka`
//! tells the servers how far each partition is done, but only what `done` noted.

use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_values::text;
use rdkafka::config::RDKafkaLogLevel;
use rdkafka::consumer::base_consumer::PartitionQueue;
use rdkafka::consumer::{BaseConsumer, Consumer as _, ConsumerContext, Rebalance};
use rdkafka::error::{KafkaError, KafkaResult, RDKafkaErrorCode};
use rdkafka::{ClientContext, TopicPartitionList};
use tokio::sync::{Notify, oneshot};
use tokio::time;

use crate::client::Client;
use crate::lines::{Lines, Partition};
use crate::messages::{Place, Received};
use crate::problems::Problem;
use crate::settings::{Group, Settings};

/// How long the thread of a member waits for something to happen before it looks whether the
/// membership ends.
const POLL: Duration = Duration::from_millis(100);

/// How long a partition that goes to another member waits for the message that is being handled.
const HAND_OVER: Duration = Duration::from_secs(10);

/// How long the program waits for the end of a membership.
const LEAVE: Duration = Duration::from_secs(15);

/// The number of bytes that the name of a topic can have in Kafka.
const LONGEST_NAME: usize = 249;

type Consumer = BaseConsumer<Watcher>;

/// A member of a group.
pub(crate) struct Member {
    shared: Arc<Shared>,
    /// Hears when the thread of the member has ended.
    left: Mutex<Option<oneshot::Receiver<()>>>,
}

/// What the thread of a member and the program share.
struct Shared {
    state: Mutex<State>,
    /// Why no more messages come. It has a lock of its own, because `librdkafka` can report a
    /// problem while a message is taken.
    problem: Mutex<Option<Problem>>,
    /// A message came, one can be given again, or a problem did.
    came: Notify,
    /// The handling of a message ended, or the membership does.
    ended: Condvar,
}

struct State {
    lines: Lines<Queue, Received>,
    /// It is there until the membership ends, on the thread of the member.
    consumer: Option<Arc<Consumer>>,
    is_leaving: bool,
}

/// The messages of a partition that wait.
struct Queue {
    messages: PartitionQueue<Watcher>,
    /// Whether there can be some. A thread of `librdkafka` sets it when the first one comes.
    can_have_some: Arc<AtomicBool>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A message on its way to the program. If it does not get there, because its task was cancelled,
/// it is given again.
pub(crate) struct Given {
    shared: Arc<Shared>,
    message: Option<Received>,
}

impl Given {
    /// A new `Some(Received)` of the program, which has the message now.
    pub(crate) fn object(mut self) -> u64 {
        match self.message.take() {
            Some(message) => text::some_object(message.object()),
            None => text::none(),
        }
    }

    /// The message, for a test, which has it now.
    #[cfg(test)]
    pub(crate) fn into_message(mut self) -> Option<Received> {
        self.message.take()
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        if let Some(message) = self.message.take() {
            let partition = message.place.partition();
            lock(&self.shared.state).lines.put_back(&partition, message);
            self.shared.came.notify_waiters();
        }
    }
}

impl Member {
    /// Joins a group. The first messages come when the group has shared out its partitions.
    pub(crate) async fn join(client: &Client, group: Group) -> Result<Member, Problem> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                lines: Lines::new(),
                consumer: None,
                is_leaving: false,
            }),
            problem: Mutex::new(None),
            came: Notify::new(),
            ended: Condvar::new(),
        });
        let (joined, has_joined) = oneshot::channel();
        let (left, has_left) = oneshot::channel();
        // It ends the membership if this function is not waited for any longer.
        let member = Member {
            shared: Arc::clone(&shared),
            left: Mutex::new(Some(has_left)),
        };
        let settings = client.settings.clone();
        let thread = thread::Builder::new().name("kafka-member".to_owned());
        let started = thread.spawn(move || {
            shared.live(&settings, &group, joined);
            // Nobody waits if the program ended.
            left.send(()).ok();
        });
        let refused =
            |reason: String| Problem::refused(format!("no thread for a member: {reason}"));
        started.map_err(|error| refused(error.to_string()))?;
        let has_joined = has_joined.await;
        has_joined.unwrap_or_else(|_| Err(refused("it stopped".to_owned())))?;
        Ok(member)
    }

    /// Waits for a message of a partition of which none is being handled.
    pub(crate) async fn next(&self) -> Result<Given, Problem> {
        loop {
            let mut came = pin!(self.shared.came.notified());
            came.as_mut().enable();
            if let Some(message) = self.shared.take() {
                return Ok(Given {
                    shared: Arc::clone(&self.shared),
                    message: Some(message),
                });
            }
            let problem = lock(&self.shared.problem).clone();
            if let Some(problem) = problem {
                return Err(problem);
            }
            came.await;
        }
    }

    /// Notes that a message is done.
    pub(crate) fn done(&self, place: &Place) {
        let mut state = lock(&self.shared.state);
        let is_ours = state.lines.end(&place.partition(), place.offset);
        // Noted under the lock, so that a partition cannot go between the end and the note.
        if let (true, Some(consumer)) = (is_ours, &state.consumer) {
            // It fails only if the partition has gone, and then the message comes again.
            let noted = consumer.store_offset(&place.topic, place.partition, place.offset);
            drop(noted);
        }
        drop(state);
        self.shared.ended.notify_all();
        self.shared.came.notify_waiters();
    }

    /// Ends the membership: tells the servers what is done, and gives the partitions to the other
    /// members at once.
    pub(crate) async fn leave(&self) {
        self.shared.end();
        let left = lock(&self.left).take();
        if let Some(left) = left {
            drop(time::timeout(LEAVE, left).await);
        }
    }
}

impl Drop for Member {
    fn drop(&mut self) {
        self.shared.end();
    }
}

impl Queue {
    /// The next message, without waiting.
    fn next(&self) -> Option<Received> {
        // Cleared first: a message that comes from now on sets it again.
        while self.can_have_some.swap(false, Ordering::AcqRel) {
            let message = self.messages.poll(Duration::ZERO)?;
            self.can_have_some.store(true, Ordering::Release);
            // `Watcher::error` heard of an error already.
            if let Ok(message) = message {
                return Some(Received::of(&message));
            }
        }
        None
    }
}

impl Shared {
    fn take(&self) -> Option<Received> {
        let mut state = lock(&self.state);
        state
            .lines
            .take(Queue::next, |message| message.place.offset)
    }

    fn fail(&self, problem: Problem) {
        lock(&self.problem).get_or_insert(problem);
        self.came.notify_waiters();
    }

    fn end(&self) {
        lock(&self.state).is_leaving = true;
        self.ended.notify_all();
    }

    /// Runs the membership, on its own thread, until `end`.
    fn live(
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
    fn open(self: &Arc<Shared>, partitions: Vec<Partition>) {
        let mut state = lock(&self.state);
        let Some(consumer) = state.consumer.clone() else {
            return;
        };
        for partition in partitions {
            let messages = consumer.split_partition_queue(&partition.topic, partition.number);
            let Some(mut messages) = messages else {
                continue;
            };
            let can_have_some = Arc::new(AtomicBool::new(true));
            let (shared, flag) = (Arc::downgrade(self), Arc::clone(&can_have_some));
            messages.set_nonempty_callback(move || {
                flag.store(true, Ordering::Release);
                if let Some(shared) = shared.upgrade() {
                    shared.came.notify_waiters();
                }
            });
            let queue = Queue {
                messages,
                can_have_some,
            };
            state.lines.open(partition, queue);
        }
        drop(state);
        self.came.notify_waiters();
    }

    /// Leaves partitions to another member. The messages that wait are left out, and the one that
    /// is being handled may end first, so that it does not come again.
    fn hand_over(&self, partitions: &[Partition]) {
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
    fn lose(&self, partitions: &[Partition]) {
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
    let found = found.topics().iter().find(|one| one.name() == topic);
    let Some(found) = found else {
        return Err(Problem::NoTopic(topic.to_owned()));
    };
    match found.error().map(RDKafkaErrorCode::from) {
        Some(code) if is_lasting(code) => Err(Problem::of_code(topic, code)),
        _ => Ok(()),
    }
}

/// Whether trying again does not help against an error.
fn is_lasting(code: RDKafkaErrorCode) -> bool {
    use RDKafkaErrorCode as Code;
    matches!(
        code,
        Code::UnknownTopicOrPartition
            | Code::UnknownTopic
            | Code::InvalidTopic
            | Code::TopicAuthorizationFailed
            | Code::GroupAuthorizationFailed
            | Code::ClusterAuthorizationFailed
            | Code::InvalidGroupId
            | Code::InconsistentGroupProtocol
            | Code::InvalidSessionTimeout
            | Code::Fatal
    )
}

fn named(partitions: &TopicPartitionList) -> Vec<Partition> {
    let named = partitions.elements().into_iter();
    named
        .map(|partition| Partition {
            topic: partition.topic().to_owned(),
            number: partition.partition(),
        })
        .collect()
}

/// What `librdkafka` calls when something happens to a member.
struct Watcher {
    shared: Arc<Shared>,
    topics: Vec<String>,
}

impl ClientContext for Watcher {
    fn log(&self, _: RDKafkaLogLevel, _: &str, _: &str) {}

    fn stats_raw(&self, _: &[u8]) {}

    /// Servers that cannot be reached are tried again without an end.
    fn error(&self, error: KafkaError, reason: &str) {
        let Some(code) = error.rdkafka_error_code().filter(|code| is_lasting(*code)) else {
            return;
        };
        let named = |topic: &&String| reason.split(": ").any(|part| part == topic.as_str());
        let topic = self.topics.iter().find(named).map_or("", String::as_str);
        self.shared.fail(Problem::of_code(topic, code));
    }
}

impl ConsumerContext for Watcher {
    fn pre_rebalance(&self, consumer: &Consumer, change: &Rebalance<'_>) {
        match change {
            Rebalance::Assign(partitions) => self.shared.open(named(partitions)),
            Rebalance::Revoke(partitions) if consumer.assignment_lost() => {
                self.shared.lose(&named(partitions));
            }
            Rebalance::Revoke(partitions) => self.shared.hand_over(&named(partitions)),
            Rebalance::Error(_) => {}
        }
    }

    fn commit_callback(&self, result: KafkaResult<()>, _: &TopicPartitionList) {
        if let Err(error) = result {
            self.error(error, "");
        }
    }
}
