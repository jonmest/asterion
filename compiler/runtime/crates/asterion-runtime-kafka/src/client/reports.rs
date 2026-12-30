//! What `librdkafka` says on its own to the client that sends: how its connections go, and which
//! messages are kept.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use asterion_runtime_io::notices::Notices;
use rdkafka::ClientContext;
use rdkafka::bindings::{rd_kafka_message_status, rd_kafka_msg_status_t};
use rdkafka::config::RDKafkaLogLevel;
use rdkafka::error::KafkaError;
use rdkafka::message::{BorrowedMessage, Message as _};
use rdkafka::producer::{DeliveryResult, ProducerContext};
use rdkafka::statistics::Statistics;
use tokio::sync::{oneshot, watch};

use crate::messages::Place;
use crate::notices::Servers;
use crate::problems::{Fate, Hope, Problem, Reason, Sent};
use crate::settings::Settings;

/// What `librdkafka` calls the lines about connections in its log.
pub(crate) const CONNECTION: &str = "FAIL";

/// Where a message was kept, or why it was not.
pub(crate) type Kept = Result<Place, Problem>;

/// Who waits for a message to be kept.
pub(crate) type Waiting = Box<oneshot::Sender<Kept>>;

/// What the client was told so far.
pub(crate) struct Reports {
    servers: Mutex<Servers>,
    notices: Arc<Notices>,
    /// Why a server cannot be reached.
    why: watch::Sender<Option<Reason>>,
    /// Whether a server answered once. Before that, `Client::open` says what is wrong.
    has_begun: AtomicBool,
}

impl Reports {
    pub(crate) fn new(settings: &Settings, notices: Arc<Notices>) -> Reports {
        Reports {
            servers: Mutex::new(Servers::new(&settings.servers)),
            notices,
            why: watch::Sender::new(None),
            has_begun: AtomicBool::new(false),
        }
    }

    /// From here on, a person hears of servers that are away.
    pub(crate) fn begin(&self) {
        self.has_begun.store(true, Ordering::Release);
    }

    pub(crate) fn servers(&self) -> MutexGuard<'_, Servers> {
        self.servers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Why a server cannot be reached: the last reason, or the first one that leaves no hope.
    pub(crate) fn why(&self) -> Option<Reason> {
        self.why.borrow().clone()
    }

    /// Ends when it makes no sense to wait for a connection any longer.
    pub(crate) async fn hopeless(&self) {
        let mut why = self.why.subscribe();
        let is_hopeless = |why: &Option<Reason>| why.as_ref().is_some_and(is_final);
        // This ends only when that is so, because the sender is in `self`.
        why.wait_for(is_hopeless).await.ok();
    }
}

/// Whether trying again does not help.
fn is_final(reason: &Reason) -> bool {
    reason.hope == Hope::None
}

impl ClientContext for Reports {
    fn log(&self, _: RDKafkaLogLevel, about: &str, line: &str) {
        if about != CONNECTION {
            return;
        }
        let Some(reason) = self.servers().failed(line, Instant::now()) else {
            return;
        };
        self.why.send_if_modified(|why| {
            let is_news = !why.as_ref().is_some_and(is_final);
            if is_news {
                *why = Some(reason);
            }
            is_news
        });
    }

    fn stats(&self, counted: Statistics) {
        if self.has_begun.load(Ordering::Acquire) {
            let brokers = counted.brokers.values();
            self.servers().look(brokers, &self.notices, Instant::now());
        }
    }

    /// The log says the same with more words.
    fn error(&self, _: KafkaError, _: &str) {}
}

impl ProducerContext for Reports {
    type DeliveryOpaque = Waiting;

    fn delivery(&self, result: &DeliveryResult<'_>, sender: Waiting) {
        let kept = match result {
            Ok(message) => Ok(Place::of(message)),
            Err((error, message)) => {
                let why = self.servers().reason().map(Reason::to_string);
                let sent = Sent {
                    topic: message.topic(),
                    size: message.payload_len() + message.key_len(),
                };
                Err(Problem::of_sending(&sent, error, fate(message), why))
            }
        };
        // The program does not wait any more if its task was cancelled.
        drop(sender.send(kept));
    }
}

/// What is known of a message that counts as failed.
fn fate(message: &BorrowedMessage<'_>) -> Fate {
    // SAFETY: the pointer is that of a message that `librdkafka` lends us for this call.
    let status = unsafe { rd_kafka_message_status(message.ptr()) };
    if status == rd_kafka_msg_status_t::RD_KAFKA_MSG_STATUS_NOT_PERSISTED {
        Fate::NotKept
    } else {
        Fate::MayBeKept
    }
}
