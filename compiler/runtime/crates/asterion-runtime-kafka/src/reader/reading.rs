//! The thread of a reader, and what the program has of it.

use std::slice;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_io::notices::{Notice, Notices};
use rdkafka::config::RDKafkaLogLevel;
use rdkafka::consumer::{BaseConsumer, Consumer as _, ConsumerContext};
use rdkafka::error::{KafkaError, RDKafkaErrorCode};
use rdkafka::message::Message as _;
use rdkafka::statistics::Statistics;
use rdkafka::topic_partition_list::Offset;
use rdkafka::{ClientContext, TopicPartitionList};

use super::ends::Ends;
use super::steps::{Step, Steps, Taken};
use crate::blocking;
use crate::client::reports::CONNECTION;
use crate::client::{Client, Sender, topics};
use crate::member::{self, Done, Partition};
use crate::messages::Received;
use crate::native;
use crate::notices::Servers;
use crate::notices::gone::{Gone, PLACE};
use crate::problems::{Damage, Problem, codes};
use crate::settings::{LOOK_FOR_PARTITIONS, Settings, Start};

/// How long the thread waits for a message before it looks at everything else.
const POLL: Duration = Duration::from_millis(100);

/// How often it asks whether a transaction is still open, for how long it waits for an answer, and when
/// somebody should hear of it.
const ASK: Duration = Duration::from_millis(500);
const QUESTION: Duration = Duration::from_secs(1);
const HELD: Duration = Duration::from_secs(30);

/// What somebody wants to read.
pub(crate) struct Wanted {
    pub(crate) topic: String,
    pub(crate) from: Start,
    /// Whether what comes later follows.
    pub(crate) is_endless: bool,
}

/// Someone who reads a topic. The thread ends when this does.
pub(crate) struct Reader {
    steps: Arc<Steps>,
    servers: Arc<Mutex<Servers>>,
}

/// What `librdkafka` calls when something happens.
struct Watcher {
    topic: String,
    notices: Arc<Notices>,
    servers: Arc<Mutex<Servers>>,
    /// What it said last about an error.
    reason: Mutex<String>,
}

type Consumer = BaseConsumer<Watcher>;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ClientContext for Watcher {
    fn log(&self, _: RDKafkaLogLevel, about: &str, line: &str) {
        if about == CONNECTION {
            lock(&self.servers).failed(line, Instant::now());
        } else if about == PLACE
            && let Some(gone) = Gone::read(line)
        {
            self.notices.say(gone.notice());
        }
    }

    fn stats(&self, counted: Statistics) {
        let brokers = counted.brokers.values();
        lock(&self.servers).look(brokers, &self.notices, Instant::now());
    }

    fn error(&self, _: KafkaError, reason: &str) {
        reason.clone_into(&mut lock(&self.reason));
    }
}

impl ConsumerContext for Watcher {}

/// Where a reader begins, and the ends that the partitions had then.
struct Places {
    starts: Vec<Done>,
    ends: Vec<Done>,
}

/// How far a reader is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// It reads what was there, and ends then.
    Reads,
    /// It reads what was there, and goes on with what comes later.
    CatchesUp,
    /// It has everything that was there.
    Follows,
}

/// What the thread of a reader works with.
struct Reading {
    consumer: Consumer,
    asker: Sender,
    steps: Arc<Steps>,
    ends: Ends,
    /// The topic of the consumer, shared with every place that it gives.
    topic: Arc<str>,
    phase: Phase,
    /// When it asked last for the ends, and for partitions.
    asked: Option<Instant>,
    looked: Instant,
}

impl Reader {
    /// Begins to read a topic, which has to be there.
    pub(crate) async fn open(client: &Client, wanted: Wanted) -> Result<Reader, Problem> {
        let asker = client.sender().await;
        let limit = client.settings.limit;
        let (sender, topic) = (Arc::clone(&asker), wanted.topic.clone());
        let places = blocking::run(move || Places::find(&sender, &topic, wanted.from, limit));
        let places = places.await?;
        let steps = Arc::new(Steps::new());
        let servers = Arc::new(Mutex::new(Servers::new(&client.settings.servers)));
        // It ends the thread if this function is not waited for any longer.
        let reader = Reader {
            steps: Arc::clone(&steps),
            servers: Arc::clone(&servers),
        };
        let topic: Arc<str> = wanted.topic.as_str().into();
        let watcher = Watcher {
            topic: wanted.topic,
            notices: Arc::clone(&client.notices),
            servers,
            reason: Mutex::new(String::new()),
        };
        let consumer = begin(&client.settings, watcher, &places.starts)?;
        let now = Instant::now();
        let mut reading = Reading {
            consumer,
            asker,
            steps,
            ends: Ends::new(&places.starts, &places.ends, now),
            topic,
            phase: if wanted.is_endless {
                Phase::CatchesUp
            } else {
                Phase::Reads
            },
            asked: None,
            looked: now,
        };
        let thread = thread::Builder::new().name("kafka-reader".to_owned());
        let started = thread.spawn(move || reading.run());
        started.map_err(|error| Problem::refused(format!("no thread for a reader: {error}")))?;
        Ok(reader)
    }

    /// Waits for the next message.
    pub(crate) async fn next(&self) -> Result<Taken, Problem> {
        self.steps.next().await
    }

    /// The servers that are away for long, in words.
    pub(crate) fn problems(&self) -> Vec<String> {
        lock(&self.servers).problems(Instant::now())
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.steps.close();
    }
}

impl Places {
    /// Asks the servers, for as long as `limit`.
    fn find(asker: &Sender, topic: &str, from: Start, limit: Duration) -> Result<Places, Problem> {
        let until = Instant::now() + limit;
        let all = topics::partitions(asker, topic, limit)?;
        let wanted = match from {
            Start::Oldest => topics::Wanted::First,
            Start::Newest => topics::Wanted::End,
            Start::Since(time) => topics::Wanted::Since(time),
        };
        let ask = |wanted| topics::places(asker, &all, wanted, QUESTION);
        loop {
            // The ends first: what comes after them is not missed, but only left out.
            if let Some(ends) = ask(topics::Wanted::End)
                && let Some(starts) = ask(wanted)
            {
                return Ok(Places { starts, ends });
            }
            if Instant::now() >= until {
                let text = format!("no server says where the messages of `{topic}` begin and end");
                return Err(Problem::TimedOut(text));
            }
            thread::sleep(POLL);
        }
    }
}

/// Makes the client that reads from these places on.
fn begin(settings: &Settings, watcher: Watcher, starts: &[Done]) -> Result<Consumer, Problem> {
    let consumer = settings.reader(starts.len()).create_with_context(watcher);
    let consumer: Consumer = consumer.map_err(|error| Problem::of_beginning(&error, settings))?;
    let begun = consumer.incremental_assign(&from(starts));
    begun.map_err(|error| Problem::of(&error))?;
    Ok(consumer)
}

/// Partitions with the places from which they are read.
fn from(starts: &[Done]) -> TopicPartitionList {
    let mut list = TopicPartitionList::with_capacity(starts.len());
    for Done { partition, next } in starts {
        let mut place = list.add_partition(&partition.topic, partition.number);
        // Every number is a place, so this does not fail.
        place.set_offset(Offset::Offset(*next)).ok();
    }
    list
}

impl Reading {
    /// Reads until everything came, somebody closed the reader, or it fails.
    fn run(&mut self) {
        while self.steps.are_open() {
            self.reach();
            match self.consumer.poll(POLL) {
                Some(Ok(message)) => {
                    let partition = self.partition(message.partition());
                    match Received::of(&partition, &message) {
                        Some(received) => self.came(&partition, received),
                        None => self.fail_for_damage(&partition, "its headers cannot be read"),
                    }
                }
                Some(Err(KafkaError::PartitionEOF(number))) => {
                    let partition = self.partition(number);
                    self.ends.at_end(&partition);
                }
                Some(Err(error)) => self.failed(&error),
                None => {}
            }
            self.ask();
            self.look_for_partitions();
        }
    }

    fn partition(&self, number: i32) -> Partition {
        Partition {
            topic: Arc::clone(&self.topic),
            number,
        }
    }

    fn came(&mut self, partition: &Partition, received: Received) {
        let was_there = self.ends.came(partition, received.place.offset);
        if was_there || self.phase != Phase::Reads {
            self.steps.add(Step::Message(received));
        }
    }

    /// Says once that everything came that was there.
    fn reach(&mut self) {
        if self.phase == Phase::Follows || !self.ends.are_reached() {
            return;
        }
        if self.phase == Phase::Reads {
            return self.steps.finish();
        }
        self.phase = Phase::Follows;
        self.steps.add(Step::Reached);
    }

    fn failed(&self, error: &KafkaError) {
        let topic = &self.consumer.context().topic;
        let Some(code) = error.rdkafka_error_code() else {
            return;
        };
        if codes::is_lasting(code) {
            self.steps.fail(Problem::of_code(topic, code));
        } else if member::is_damage(code) {
            let reason = lock(&self.consumer.context().reason).clone();
            // Which partition it is stands only in the text.
            let number = reason.split(['[', ']']).nth(1);
            let number = number.and_then(|number| number.parse().ok()).unwrap_or(-1);
            self.fail_for_damage(&self.partition(number), &reason);
        }
    }

    fn fail_for_damage(&self, partition: &Partition, reason: &str) {
        let places = self.consumer.position().map(|list| native::done(&list));
        let places = places.unwrap_or_default();
        let place = places.iter().find(|place| place.partition == *partition);
        self.steps.fail(Problem::of_damage(&Damage {
            group: "",
            partition,
            offset: place.map_or(-1, |place| place.next.max(-1)),
            code: RDKafkaErrorCode::BadMessage,
            reason,
        }));
    }

    /// Asks up to where partitions can be read, as long as a transaction may hold them up.
    fn ask(&mut self) {
        let now = Instant::now();
        let is_soon = |asked: Instant| now.saturating_duration_since(asked) < ASK;
        if self.phase == Phase::Follows || self.asked.is_some_and(is_soon) {
            return;
        }
        let held = self.ends.held();
        if held.is_empty() {
            return;
        }
        self.asked = Some(now);
        let mut asked = native::list(&held);
        if asked.set_all_offsets(Offset::End).is_err() {
            return;
        }
        // Without the messages of transactions that are open, because this client leaves them out.
        if let Some(places) = native::places(self.consumer.client(), asked, QUESTION) {
            for place in self.ends.can_be_read(&native::done(&places)) {
                let partition = native::list(slice::from_ref(&place.partition));
                drop(self.consumer.incremental_unassign(&partition));
                drop(self.consumer.incremental_assign(&from(&[place])));
            }
        }
        if let Some((partition, time)) = self.ends.held_for(now).filter(|(_, time)| *time >= HELD) {
            let context = self.consumer.context();
            let message = "kafka: reading a topic waits for the end of a transaction";
            let notice = Notice::warning(&format!("held {partition}"), message)
                .with("topic", context.topic.as_str())
                .with("partition", partition.to_string())
                .with("seconds", time.as_secs())
                .with(
                    "next",
                    "the program that began it has to end it, and the messages after it wait",
                );
            context.notices.say(notice);
        }
    }

    /// Begins to read partitions that the topic got since, from their first messages.
    fn look_for_partitions(&mut self) {
        if self.phase == Phase::Reads || self.looked.elapsed() < LOOK_FOR_PARTITIONS {
            return;
        }
        self.looked = Instant::now();
        let topic = &self.consumer.context().topic;
        let found = match topics::partitions(&self.asker, topic, QUESTION) {
            Ok(found) => found,
            Err(problem @ Problem::NoTopic(_)) => return self.steps.fail(problem),
            Err(_) => return,
        };
        let known = self
            .consumer
            .assignment()
            .map(|list| native::partitions(&list));
        let Ok(known) = known else {
            return;
        };
        let new = found.into_iter().filter(|one| !known.contains(one));
        let new = new.map(|partition| Done { partition, next: 0 });
        let new: Vec<Done> = new.collect();
        if !new.is_empty() {
            drop(self.consumer.incremental_assign(&from(&new)));
        }
    }
}
