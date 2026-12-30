//! What the thread of a member and the program share, and what the thread does.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use std::{mem, slice};

use asterion_runtime_io::notices::Notices;
use rdkafka::TopicPartitionList;
use rdkafka::consumer::Consumer as _;
use rdkafka::error::{KafkaError, KafkaResult, RDKafkaErrorCode};
use tokio::sync::{Notify, oneshot};

use super::counted::Counted;
use super::lines::{Asking, Lines, Next, Partition};
use super::moves::{Going, QUESTION};
use super::news::News;
use super::notes::{Done, Notes};
use super::queue::Queue;
use super::starts::Starts;
use super::watcher::{Consumer, Watcher};
use crate::client::topics::{self, Wanted};
use crate::client::{Client, Sender};
use crate::messages::Received;
use crate::native;
use crate::problems::{Damage, Problem, codes};
use crate::settings::{Group, Settings};

/// How long the thread of a member waits for something to happen before it looks whether the
/// membership ends.
const POLL: Duration = Duration::from_millis(100);

/// How long a member that leaves tries to tell the servers what is done. They can refuse to hear it
/// while other members come and go.
const TELL_LAST: Duration = Duration::from_secs(8);

/// How long a member that leaves waits until its partitions are given up and it has said so.
const LEAVE_GROUP: Duration = Duration::from_secs(4);

/// What the thread of a member and the program share.
pub(super) struct Shared {
    pub(super) group: Group,
    pub(super) notices: Arc<Notices>,
    /// What asks the servers about topics.
    pub(super) asker: Sender,
    pub(super) state: Mutex<State>,
    /// Why no more messages come. It has a lock of its own, because `librdkafka` can report a
    /// problem while a message is taken.
    problem: Mutex<Option<Problem>>,
    /// What `librdkafka` said last about an error.
    reason: Mutex<String>,
    /// What `librdkafka` counted last, and what follows from it.
    pub(super) counted: Mutex<Counted>,
    /// A message came, one can be given again, or a problem did.
    pub(super) came: Notify,
}

pub(super) struct State {
    pub(super) lines: Lines<Arc<Queue>, Received>,
    pub(super) notes: Notes,
    pub(super) starts: Starts,
    pub(super) going: Option<Going>,
    pub(super) news: News,
    /// It is there until the membership ends, on the thread of the member.
    pub(super) consumer: Option<Arc<Consumer>>,
    pub(super) phase: Phase,
}

/// How far a membership is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Phase {
    Lives,
    /// The program stops: no new message begins, and those in work come to their end.
    Finishes,
    Leaves,
}

/// What a task gets that asks for a message.
pub(super) enum Taken {
    /// With how often it was tried before.
    Message(Received, u32),
    /// None is there. If one waits to be tried again, it may come then.
    Nothing(Option<Instant>),
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(super) fn new(group: Group, client: &Client, asker: Sender) -> Shared {
        Shared {
            group,
            notices: Arc::clone(&client.notices),
            asker,
            state: Mutex::new(State {
                lines: Lines::new(),
                notes: Notes::new(),
                starts: Starts::new(),
                going: None,
                news: News::default(),
                consumer: None,
                phase: Phase::Lives,
            }),
            problem: Mutex::new(None),
            reason: Mutex::new(String::new()),
            counted: Mutex::new(Counted::new(&client.settings.servers)),
            came: Notify::new(),
        }
    }

    /// Takes a message for a task, or fails if no more come.
    pub(super) fn take(&self, task: u64) -> Result<Taken, Problem> {
        // First, so that the messages of other partitions cannot hide it.
        self.fail_if_broken()?;
        loop {
            let now = Instant::now();
            let (partition, queue) = {
                let mut state = lock(&self.state);
                if state.phase != Phase::Lives || state.notes.are_late(now) {
                    return Ok(Taken::Nothing(None));
                }
                let asking = Asking { task, now };
                let offset = |message: &Received| message.place.offset;
                match state.lines.take(asking, |queue| queue.has_some(), offset) {
                    None => return Ok(Taken::Nothing(state.lines.next_try())),
                    Some(Next::Message(message)) => {
                        let place = &message.place;
                        let tries = state.lines.tries(&place.partition(), place.offset);
                        return Ok(Taken::Message(message, tries));
                    }
                    Some(Next::Line(partition, queue)) => (partition, queue),
                }
            };
            let found = queue.next(self);
            let mut state = lock(&self.state);
            match found {
                // What was found comes again after the next start.
                _ if state.phase != Phase::Lives => state.lines.leave(&partition),
                None => state.lines.leave(&partition),
                Some(message) if state.lines.begin(&partition, message.place.offset) => {
                    return Ok(Taken::Message(message, 0));
                }
                // Its partition goes to another member, which gets it.
                Some(_) => {}
            }
        }
    }

    /// Fails if no more messages come.
    pub(super) fn fail_if_broken(&self) -> Result<(), Problem> {
        lock(&self.problem).clone().map_or(Ok(()), Err)
    }

    /// Fails because the messages of a partition cannot be read any further.
    pub(super) fn fail_for_damage(
        &self,
        partition: &Partition,
        code: RDKafkaErrorCode,
        reason: &str,
    ) {
        self.fail(Problem::of_damage(&Damage {
            group: &self.group.name,
            partition,
            offset: self.next_of(partition).unwrap_or(-1),
            code,
            reason,
        }));
    }

    /// The offset of the first message of a partition that was not read yet.
    fn next_of(&self, partition: &Partition) -> Option<i64> {
        let consumer = lock(&self.state).consumer.clone()?;
        let find = |list: TopicPartitionList| {
            let mut places = native::done(&list).into_iter();
            let place = places.find(|place| place.partition == *partition);
            place.map(|place| place.next).filter(|next| *next >= 0)
        };
        let read = consumer.position().ok().and_then(find);
        let asked = || native::list(slice::from_ref(partition));
        let known = || find(consumer.committed_offsets(asked(), QUESTION).ok()?);
        let first = || {
            let places = topics::places(
                &self.asker,
                slice::from_ref(partition),
                Wanted::First,
                QUESTION,
            );
            places?.first().map(|place| place.next)
        };
        read.or_else(known).or_else(first)
    }

    pub(super) fn note_reason(&self, reason: &str) {
        reason.clone_into(&mut lock(&self.reason));
    }

    /// What `librdkafka` said last about an error, which nobody took yet.
    pub(super) fn take_reason(&self) -> String {
        mem::take(&mut lock(&self.reason))
    }

    /// Fails because of an error that does not go away. Servers that cannot be reached are tried again
    /// without an end.
    pub(super) fn fail_if_lasting(&self, topic: &str, error: &KafkaError) {
        let code = error.rdkafka_error_code();
        if let Some(code) = code.filter(|code| codes::is_lasting(*code)) {
            self.fail(Problem::of_code(topic, code));
        }
    }

    pub(super) fn fail(&self, problem: Problem) {
        lock(&self.problem).get_or_insert(problem);
        self.came.notify_waiters();
    }

    /// The work of a task on a message of this partition ends now, by `end`. Then somebody has to look
    /// for the next message, or hears that there is no work left.
    pub(super) fn end_work(&self, partition: &Partition, task: u64, end: impl FnOnce(&mut State)) {
        let mut state = lock(&self.state);
        let has_worked = task != 0 && state.lines.worker(partition) == task;
        end(&mut state);
        let phase = state.phase;
        drop(state);
        if phase != Phase::Lives {
            self.came.notify_waiters();
        } else if !has_worked {
            self.came.notify_one();
        }
        // The task that got the message itself asks for the next one at once: waking another one for
        // that made reading a third slower. If it does not ask, `turn` wakes one.
    }

    pub(super) fn end(&self) {
        lock(&self.state).phase = Phase::Leaves;
    }

    /// Runs the membership, on its own thread, until `end`.
    pub(super) fn live(
        self: Arc<Shared>,
        settings: &Settings,
        partitions: &[Partition],
        joined: oneshot::Sender<Result<(), Problem>>,
    ) {
        let consumer = match self.start(settings, partitions) {
            Ok(consumer) => consumer,
            Err(problem) => return drop(joined.send(Err(problem))),
        };
        if joined.send(Ok(())).is_ok() {
            while lock(&self.state).phase != Phase::Leaves {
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
        // A task can still look for a message, for a moment.
        while Arc::strong_count(&consumer) > 1 {
            thread::sleep(Duration::from_millis(1));
        }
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
            Some(Err(error)) => self.fail_if_lasting("", &error),
            None => {}
        }
        self.settle(consumer);
        self.tell(consumer);
        self.let_go(consumer);
        self.rest(consumer);
        self.say_news(consumer);
        self.came.notify_one();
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
        let mut state = lock(&self.state);
        let now = Instant::now();
        let were_late = state.notes.are_late(now);
        state.notes.answered(told);
        if were_late && !state.notes.are_late(now) {
            self.came.notify_waiters();
        }
    }

    /// Joins the group. Its topics have these partitions together.
    fn start(
        self: &Arc<Shared>,
        settings: &Settings,
        partitions: &[Partition],
    ) -> Result<Arc<Consumer>, Problem> {
        let watcher = Watcher {
            shared: Arc::clone(self),
        };
        let config = settings.member(&self.group, partitions.len());
        let consumer: KafkaResult<Consumer> = config.create_with_context(watcher);
        let consumer = consumer.map_err(|error| Problem::of_beginning(&error, settings));
        let consumer = Arc::new(consumer?);
        self.say_where_it_begins(&consumer, partitions);
        lock(&self.state).consumer = Some(Arc::clone(&consumer));
        let topics: Vec<&str> = self.group.topics.iter().map(String::as_str).collect();
        let subscribed = consumer.subscribe(&topics);
        subscribed.map_err(|error| Problem::of(&error))?;
        Ok(consumer)
    }
}

impl State {
    /// Whether the servers know everything, and no partition is on its way to another member.
    fn is_settled(&self) -> bool {
        self.notes.are_told() && self.going.is_none()
    }
}
