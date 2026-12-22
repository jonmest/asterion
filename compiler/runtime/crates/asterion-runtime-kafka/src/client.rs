//! The connection of a program to the servers of Kafka, and what sends its messages.

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_io::{race, reactor};
use rdkafka::error::{KafkaError, RDKafkaErrorCode};
use rdkafka::producer::{BaseRecord, Producer as _, ThreadedProducer};
use tokio::sync::{Mutex as Lock, oneshot};
use tokio::time::{self, Instant};

use crate::blocking::{self, EndsElsewhere};
use crate::messages::{self, Place, Record};
use crate::problems::{Fate, Problem};
use crate::reports::{Kept, Reports, Waiting};
use crate::settings::Settings;

/// The time until a message is tried again for which there was no room in the memory.
const NO_ROOM: Duration = Duration::from_millis(20);

/// A topic to ask for when only the answer matters: Kafka keeps in it what groups are done with.
/// Asking for no topic in particular would give all of them.
const ANY_TOPIC: &str = "__consumer_offsets";

/// What sends messages, with a thread of its own that hears which ones are kept.
type Producer = ThreadedProducer<Reports>;

/// Connections to the servers.
pub(crate) struct Client {
    pub(crate) settings: Settings,
    /// Made for the first message, because a program that only reads needs none.
    producer: Lock<Option<Arc<EndsElsewhere<Producer>>>>,
}

impl Client {
    /// Connects to one of the servers, so that wrong ones or a wrong password show at once.
    pub(crate) async fn open(settings: Settings) -> Result<Client, Problem> {
        let config = settings.asker();
        let for_problem = settings.clone();
        let made = blocking::run(move || {
            let asker: Result<Producer, KafkaError> = config.create_with_context(Reports::new());
            // It reads the root certificates.
            asker.map_err(|error| Problem::of_connecting(error.to_string(), &for_problem))
        });
        let asker = made.await?;
        let reports = Arc::clone(asker.client().context());
        let limit = settings.limit;
        let answer = blocking::run(move || {
            let answer = asker.client().fetch_metadata(Some(ANY_TOPIC), limit);
            answer.map(drop).map_err(|error| Problem::of(&error))
        });
        let answer = race::unless(answer, reports.hopeless()).await;
        if !matches!(answer, Some(Ok(()))) {
            let late = || format!("no server answered within {limit:?}");
            let reason = reports.last().unwrap_or_else(late);
            return Err(Problem::of_connecting(reason, &settings));
        }
        Ok(Client {
            settings,
            producer: Lock::new(None),
        })
    }

    async fn producer(&self) -> Result<Arc<EndsElsewhere<Producer>>, Problem> {
        let mut producer = self.producer.lock().await;
        if let Some(producer) = producer.as_ref() {
            return Ok(Arc::clone(producer));
        }
        let config = self.settings.producer();
        let made = blocking::run(move || {
            let made = config.create_with_context(Reports::new());
            made.map_err(|error| Problem::of(&error))
        });
        let made = Arc::new(EndsElsewhere::new(made.await?));
        *producer = Some(Arc::clone(&made));
        Ok(made)
    }

    /// Sends messages in their order, and waits until each is kept.
    pub(crate) async fn send(&self, records: Vec<Record>) -> Result<Vec<Place>, Problem> {
        let producer = self.producer().await?;
        let mut on_the_way = Vec::with_capacity(records.len());
        let mut failed = None;
        for record in &records {
            match self.start(&producer, record).await {
                Ok(sent) => on_the_way.push(sent),
                Err(problem) => {
                    failed = Some(problem);
                    break;
                }
            }
        }
        let mut places = Vec::with_capacity(on_the_way.len());
        for sent in on_the_way {
            let ended = || Err(Problem::refused("the client of Kafka stopped".to_owned()));
            match sent.await.unwrap_or_else(|_| ended()) {
                Ok(place) => places.push(place),
                Err(problem) => failed = Some(failed.unwrap_or(problem)),
            }
        }
        match failed {
            None => Ok(places),
            Some(problem) => {
                self.give_up(&producer).await;
                Err(problem)
            }
        }
    }

    /// Gives a message to `librdkafka`, which copies it, as soon as there is room for it.
    async fn start(
        &self,
        producer: &EndsElsewhere<Producer>,
        record: &Record,
    ) -> Result<oneshot::Receiver<Kept>, Problem> {
        let until = Instant::now() + self.settings.limit;
        loop {
            let (sender, receiver) = oneshot::channel();
            let Some(producer) = producer.get() else {
                return Err(Problem::refused("the client of Kafka stopped".to_owned()));
            };
            let error = match producer.send(base_record(record, Box::new(sender))) {
                Ok(()) => return Ok(receiver),
                Err((error, _)) => error,
            };
            let is_full = error.rdkafka_error_code() == Some(RDKafkaErrorCode::QueueFull);
            if !is_full || Instant::now() >= until {
                return Err(Problem::of_sending(
                    &record.topic,
                    &error,
                    Fate::NotKept,
                    None,
                ));
            }
            time::sleep(NO_ROOM).await;
        }
    }

    /// Forgets what sends the messages if it cannot go on, so that the next message gets a new one.
    async fn give_up(&self, broken: &Arc<EndsElsewhere<Producer>>) {
        let fatal = broken.get().and_then(|made| made.client().fatal_error());
        if fatal.is_some() {
            let mut producer = self.producer.lock().await;
            producer.take_if(|producer| Arc::ptr_eq(producer, broken));
        }
    }

    /// Ends the connections, without waiting for it. Every message that the program waited for is
    /// kept already, and one that it did not wait for gets the time that is left to it.
    pub(crate) fn close(self: Arc<Client>) {
        drop(reactor::tokio().spawn(async move {
            let producer = self.producer.lock().await.take();
            let limit = self.settings.limit;
            let ended = blocking::run(move || {
                if let Some(producer) = producer.as_ref().and_then(|made| made.get()) {
                    drop(producer.flush(limit));
                }
                Ok(())
            });
            drop(ended.await);
        }));
    }
}

/// A message as `librdkafka` takes it, with who waits for it.
fn base_record(record: &Record, sender: Waiting) -> BaseRecord<'_, [u8], [u8], Waiting> {
    let mut made = BaseRecord::with_opaque_to(&record.topic, sender);
    if let Some(key) = &record.key {
        made = made.key(key.as_slice());
    }
    if let Some(value) = &record.value {
        made = made.payload(value.as_slice());
    }
    made.headers(messages::native_headers(&record.headers))
}
