//! What `librdkafka` says on its own about connections and messages. It never prints: its log and
//! its statistics end here, and the last problem of a connection becomes the text of a failure.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rdkafka::ClientContext;
use rdkafka::bindings::{rd_kafka_message_status, rd_kafka_msg_status_t};
use rdkafka::config::RDKafkaLogLevel;
use rdkafka::error::{KafkaError, RDKafkaErrorCode};
use rdkafka::message::{BorrowedMessage, Message as _};
use rdkafka::producer::{DeliveryResult, ProducerContext};
use tokio::sync::{oneshot, watch};
use tokio::time;

use crate::messages::Place;
use crate::problems::{Fate, Problem};

/// How long to go on after every server failed once. The name of a server can stand for several
/// addresses, and each attempt takes only one of them.
const MORE_ATTEMPTS: Duration = Duration::from_secs(2);

/// How connecting goes, as far as it is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempts {
    Going,
    /// Every server failed once.
    AllFailed,
    /// A server refused the login.
    Refused,
}

/// Where a message was kept, or why it was not.
pub(crate) type Kept = Result<Place, Problem>;

/// Who waits for a message to be kept.
pub(crate) type Waiting = Box<oneshot::Sender<Kept>>;

/// What a client was told so far.
pub(crate) struct Reports {
    last: Mutex<Option<String>>,
    attempts: watch::Sender<Attempts>,
}

impl Reports {
    pub(crate) fn new() -> Reports {
        Reports {
            last: Mutex::new(None),
            attempts: watch::Sender::new(Attempts::Going),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Option<String>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The last problem of a connection.
    pub(crate) fn last(&self) -> Option<String> {
        self.lock().clone()
    }

    /// Ends when it makes no sense to wait for a connection any longer.
    pub(crate) async fn hopeless(&self) {
        let mut attempts = self.attempts.subscribe();
        let failed = attempts.wait_for(|attempts| *attempts != Attempts::Going);
        let is_refused = failed.await.is_ok_and(|now| *now == Attempts::Refused);
        if !is_refused {
            let refused = attempts.wait_for(|attempts| *attempts == Attempts::Refused);
            drop(time::timeout(MORE_ATTEMPTS, refused).await);
        }
    }
}

impl ClientContext for Reports {
    fn log(&self, _: RDKafkaLogLevel, _: &str, _: &str) {}

    fn stats_raw(&self, _: &[u8]) {}

    fn error(&self, error: KafkaError, reason: &str) {
        let now = match error.rdkafka_error_code() {
            Some(RDKafkaErrorCode::AllBrokersDown) => Attempts::AllFailed,
            Some(RDKafkaErrorCode::Authentication) => Attempts::Refused,
            _ => Attempts::Going,
        };
        // That all servers failed says less than why one of them did.
        if now != Attempts::AllFailed {
            *self.lock() = Some(reason.to_owned());
        }
        if now != Attempts::Going {
            self.attempts.send_replace(now);
        }
    }
}

impl ProducerContext for Reports {
    type DeliveryOpaque = Waiting;

    fn delivery(&self, result: &DeliveryResult<'_>, sender: Waiting) {
        let kept = match result {
            Ok(message) => Ok(Place::of(message)),
            Err((error, message)) => {
                let topic = message.topic();
                Err(Problem::of_sending(
                    topic,
                    error,
                    fate(message),
                    self.last(),
                ))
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
