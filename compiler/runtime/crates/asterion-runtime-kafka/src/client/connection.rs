//! Connecting to the servers, sending messages, and closing the connections.

use std::future;
use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_io::race;
use rdkafka::error::{KafkaError, RDKafkaErrorCode};
use rdkafka::producer::{BaseRecord, Producer as _, ThreadedProducer};
use tokio::sync::{Mutex as Lock, oneshot};
use tokio::time::{self, Instant};

use super::reports::{Kept, Reports, Waiting};
use super::topics;
use crate::blocking::{self, EndsElsewhere};
use crate::messages::{self, Place, Record};
use crate::notices::{self, Notice, Notices, writing};
use crate::problems::{Fate, Problem, Sent};
use crate::settings::Settings;

/// The time until a message is tried again for which there was no room in the memory.
const NO_ROOM: Duration = Duration::from_millis(20);

/// How long the first question to the servers waits before it is asked again, and the time in between.
const QUESTION: Duration = Duration::from_secs(5);
const PAUSE: Duration = Duration::from_millis(200);

/// How long nothing is said while no server answers the first question.
const QUIET: Duration = Duration::from_secs(2);

/// How long the other servers have to answer after one of them refused the program.
const OTHERS: Duration = Duration::from_secs(1);

/// How long the end of a client waits for messages that nobody waits for any more. After a request to
/// stop, the messages in work and the end of memberships come before (`operations.rs`), and what starts
/// programs ends them by force after 30 seconds.
const CLOSE: Duration = Duration::from_secs(4);

/// How long the end of a client waits until its last notice is written.
const WRITE: Duration = Duration::from_millis(500);

/// What sends messages, with a thread of its own that hears which ones are kept.
type Producer = ThreadedProducer<Reports>;

/// What sends messages. It ends when nobody uses it any more.
pub(crate) type Sender = Arc<EndsElsewhere<Producer>>;

/// Connections to the servers.
pub(crate) struct Client {
    pub(crate) settings: Settings,
    pub(crate) notices: Arc<Notices>,
    /// Made when the program connects, because it needs a moment before it can send.
    sender: Lock<Sender>,
}

/// Makes what sends messages. It does not wait for a connection.
async fn begin(settings: &Settings, notices: &Arc<Notices>) -> Result<Sender, Problem> {
    let (config, settings) = (settings.producer(), settings.clone());
    let reports = Reports::new(&settings, Arc::clone(notices));
    let made = blocking::run(move || {
        let made: Result<Producer, KafkaError> = config.create_with_context(reports);
        made.map_err(|error| Problem::of_beginning(&error, &settings))
    });
    Ok(Arc::new(EndsElsewhere::new(made.await?)))
}

impl Client {
    /// Connects to one of the servers, so that wrong ones or a wrong password show at once. Servers that
    /// are not there yet are tried again until the limit is up.
    pub(crate) async fn open(settings: Settings) -> Result<Client, Problem> {
        let notices = Arc::new(Notices::new());
        let sender = begin(&settings, &notices).await?;
        let stopped = || Problem::refused("the client of Kafka stopped".to_owned());
        let reports = Arc::clone(sender.get().ok_or_else(stopped)?.client().context());
        let begun = Instant::now();
        let say = async {
            time::sleep(QUIET).await;
            let left = notices::seconds(settings.limit.saturating_sub(QUIET));
            let why = reports.why();
            let why = why.map_or_else(String::new, |why| format!(" ({why})"));
            let text = format!("no server answers yet{why}; they are tried for {left} more");
            notices.say(Notice::warning("connecting", &text));
            future::pending::<()>().await;
        };
        let answer = async {
            time::timeout(settings.limit, first_answer(&sender))
                .await
                .ok()
        };
        let hopeless = async {
            reports.hopeless().await;
            // Another server can be one that works.
            if settings.servers.contains(',') {
                time::sleep(OTHERS).await;
            }
        };
        let answer = race::unless(answer, race::either(hopeless, say)).await;
        if answer.flatten().is_none() {
            return Err(Problem::of_connecting(reports.why(), begun.elapsed()));
        }
        reports.begin();
        Ok(Client {
            settings,
            notices,
            sender: Lock::new(sender),
        })
    }

    pub(crate) async fn sender(&self) -> Sender {
        Arc::clone(&*self.sender.lock().await)
    }

    /// Sends messages in their order, and waits until each is kept.
    pub(crate) async fn send(&self, records: Vec<Record>) -> Result<Vec<Place>, Problem> {
        let sender = self.sender().await;
        let mut on_the_way = Vec::with_capacity(records.len());
        let mut unsent = None;
        for record in &records {
            match self.start(&sender, record).await {
                Ok(sent) => on_the_way.push((record, sent)),
                Err(problem) => {
                    unsent = Some((record, problem));
                    break;
                }
            }
        }
        let mut places = Vec::with_capacity(on_the_way.len());
        let mut failed = None;
        for (record, sent) in on_the_way {
            let ended = || Err(Problem::refused("the client of Kafka stopped".to_owned()));
            match sent.await.unwrap_or_else(|_| ended()) {
                Ok(place) => places.push(place),
                Err(problem) => failed = Some(failed.unwrap_or((record, problem))),
            }
        }
        // The first message that was not kept says why.
        let Some((record, problem)) = failed.or(unsent) else {
            return Ok(places);
        };
        self.give_up(&sender).await;
        if let Problem::TimedOut(text) = &problem
            && !text.contains(": ")
        {
            let why = topics::why_late(&sender, &record.topic).await;
            return Err(Problem::TimedOut(format!("{text}: {why}")));
        }
        Err(problem)
    }

    /// Gives a message to `librdkafka`, which copies it, as soon as there is room for it.
    async fn start(
        &self,
        sender: &Sender,
        record: &Record,
    ) -> Result<oneshot::Receiver<Kept>, Problem> {
        let until = Instant::now() + self.settings.limit;
        loop {
            let (kept, receiver) = oneshot::channel();
            let Some(producer) = sender.get() else {
                return Err(Problem::refused("the client of Kafka stopped".to_owned()));
            };
            let error = match producer.send(base_record(record, Box::new(kept))) {
                Ok(()) => return Ok(receiver),
                Err((error, _)) => error,
            };
            let is_full = error.rdkafka_error_code() == Some(RDKafkaErrorCode::QueueFull);
            if !is_full || Instant::now() >= until {
                let sent = Sent {
                    topic: &record.topic,
                    size: record.size(),
                };
                return Err(Problem::of_sending(&sent, &error, Fate::NotKept, None));
            }
            time::sleep(NO_ROOM).await;
        }
    }

    /// Puts another one in the place of what sends the messages if it cannot go on.
    async fn give_up(&self, broken: &Sender) {
        let fatal = broken.get().and_then(|made| made.client().fatal_error());
        if fatal.is_none() {
            return;
        }
        let mut sender = self.sender.lock().await;
        if Arc::ptr_eq(&sender, broken)
            && let Ok(new) = begin(&self.settings, &self.notices).await
        {
            if let Some(producer) = new.get() {
                producer.client().context().begin();
            }
            *sender = new;
        }
    }

    /// What is wrong with the connections now, in words.
    pub(crate) fn problems(&self) -> Vec<String> {
        // Who puts another sender in the place of this one has it in a moment.
        let sender = self
            .sender
            .try_lock()
            .ok()
            .map(|sender| Arc::clone(&sender));
        let producer = sender.as_ref().and_then(|sender| sender.get());
        let now = Instant::now().into_std();
        producer.map_or_else(Vec::new, |producer| {
            let servers = producer.client().context().servers();
            servers.problems(now)
        })
    }

    /// Ends the connections. Every message that the program waited for is kept already. One whose task
    /// was cancelled gets a moment, and a line says so if it is not kept then.
    pub(crate) async fn close(&self) {
        let sender = self.sender().await;
        let limit = CLOSE.min(self.settings.limit);
        let notices = Arc::clone(&self.notices);
        let ended = blocking::run(move || {
            let Some(producer) = sender.get() else {
                return Ok(());
            };
            drop(producer.flush(limit));
            if let left @ 1.. = producer.in_flight_count() {
                let why = producer.client().context().servers().reason().cloned();
                let why = why.map_or_else(String::new, |why| format!(" ({why})"));
                let count = notices::messages(left.into());
                let text = format!(
                    "the program ends, and {count} that no task waited for any more may not be \
                     kept{why}"
                );
                notices.say(Notice::error("closing", &text));
            }
            notices.end();
            writing::finish(WRITE);
            Ok(())
        });
        drop(ended.await);
    }
}

/// Asks the servers until one of them answers.
async fn first_answer(sender: &Sender) {
    loop {
        let asker = Arc::clone(sender);
        let answer = blocking::run(move || {
            let Some(asker) = asker.get() else {
                return Ok(false);
            };
            let answer = asker.client().fetch_metadata(Some(topics::ANY), QUESTION);
            Ok(answer.is_ok())
        });
        if answer.await == Ok(true) {
            return;
        }
        time::sleep(PAUSE).await;
    }
}

/// A message as `librdkafka` takes it, with who waits for it.
fn base_record(record: &Record, kept: Waiting) -> BaseRecord<'_, [u8], [u8], Waiting> {
    let mut made = BaseRecord::with_opaque_to(&record.topic, kept);
    if let Some(key) = &record.key {
        made = made.key(key.as_slice());
    }
    if let Some(value) = &record.value {
        made = made.payload(value.as_slice());
    }
    made.headers(messages::native_headers(&record.headers))
}
