//! What went wrong with Kafka: the variants of `KafkaError` that the client makes.

use std::time::Duration;

use asterion_runtime_io::results;
use asterion_runtime_values::{text, values};
use rdkafka::error::{KafkaError, RDKafkaErrorCode};

use super::codes::{self, Texts};
use super::reasons::Reason;
use crate::member::Partition;
use crate::notices;
use crate::settings::{BATCH, Settings};

/// A failure of Kafka, in the order of the variants of `KafkaError`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Problem {
    NotConnected(String),
    TimedOut(String),
    NoTopic(String),
    Rejected { code: String, message: String },
}

/// What became of a message that counts as failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fate {
    NotKept,
    MayBeKept,
}

/// A message that was not sent.
pub(crate) struct Sent<'message> {
    pub(crate) topic: &'message str,
    pub(crate) size: usize,
}

/// The next message of a partition that cannot be read.
pub(crate) struct Damage<'member> {
    pub(crate) group: &'member str,
    pub(crate) partition: &'member Partition,
    pub(crate) code: RDKafkaErrorCode,
    /// What `librdkafka` says about it, or nothing.
    pub(crate) reason: &'member str,
}

impl Problem {
    /// A refusal of the client itself.
    pub(crate) fn refused(message: String) -> Problem {
        Problem::Rejected {
            code: String::new(),
            message,
        }
    }

    /// The problem of an error of the client that has nothing to do with one topic.
    pub(crate) fn of(error: &KafkaError) -> Problem {
        Problem::about("", error)
    }

    /// The problem of a client that cannot begin, with the text of `librdkafka`. It reads the root
    /// certificates then.
    pub(crate) fn of_beginning(error: &KafkaError, settings: &Settings) -> Problem {
        // Its text has the value, which can be a password.
        if matches!(error, KafkaError::ClientConfig(..)) {
            return Problem::of(error);
        }
        let text = error.to_string();
        Problem::NotConnected(match settings.roots() {
            Some(roots) if text.contains("ssl.ca.location") => {
                format!("there are no root certificates in {roots}")
            }
            _ => text,
        })
    }

    /// The problem of a client that got no answer for `time`, with the reason if there is one.
    pub(crate) fn of_connecting(reason: Option<Reason>, time: Duration) -> Problem {
        let late = || format!("no server answered within {}", notices::seconds(time));
        Problem::NotConnected(reason.map_or_else(late, |reason| reason.to_string()))
    }

    /// The problem of a message that was not sent. `why` says why its server cannot be reached. Without
    /// it, `Client::send` asks what is wrong with the topic. It is never `NotConnected`, which says that
    /// sending again is safe: the messages before this one may have been kept.
    pub(crate) fn of_sending(
        sent: &Sent<'_>,
        error: &KafkaError,
        fate: Fate,
        why: Option<String>,
    ) -> Problem {
        let Sent { topic, size } = *sent;
        let is_large = Some(RDKafkaErrorCode::MessageSizeTooLarge);
        if error.rdkafka_error_code() == is_large {
            return Problem::Rejected {
                code: Texts::of(RDKafkaErrorCode::MessageSizeTooLarge).name,
                message: too_large(topic, size),
            };
        }
        let problem = Problem::about(topic, error);
        if !matches!(problem, Problem::TimedOut(_) | Problem::NotConnected(_)) {
            return problem;
        }
        let kept = match fate {
            Fate::MayBeKept => "the message may have been kept",
            Fate::NotKept => "the message was not kept",
        };
        let why = why.map_or_else(String::new, |why| format!(": {why}"));
        Problem::TimedOut(format!("{kept}{why}"))
    }

    /// The problem of an error of the client with a topic.
    pub(crate) fn about(topic: &str, error: &KafkaError) -> Problem {
        if let Some(code) = error.rdkafka_error_code() {
            return Problem::of_code(topic, code);
        }
        // The whole text would have the value, which can be a password.
        Problem::refused(if let KafkaError::ClientConfig(_, _, name, _) = error {
            format!("the client of Kafka does not take the value of `{name}`")
        } else {
            error.to_string()
        })
    }

    /// The problem of an error of `librdkafka` or of a server with a topic.
    pub(crate) fn of_code(topic: &str, code: RDKafkaErrorCode) -> Problem {
        use RDKafkaErrorCode as Code;
        if matches!(
            code,
            Code::UnknownTopicOrPartition | Code::UnknownTopic | Code::UnknownPartition
        ) {
            return Problem::NoTopic(topic.to_owned());
        }
        let Texts { name, message } = Texts::of(code);
        let message = match (codes::own_text(code), topic) {
            (Some(text), "") => text.to_owned(),
            (Some(text), _) => format!("the topic `{topic}`: {text}"),
            (None, "") => message,
            (None, _) => format!("the topic `{topic}`: {message}"),
        };
        if matches!(
            code,
            Code::MessageTimedOut
                | Code::OperationTimedOut
                | Code::RequestTimedOut
                | Code::QueueFull
        ) {
            return Problem::TimedOut(message);
        }
        if matches!(
            code,
            Code::BrokerTransportFailure
                | Code::AllBrokersDown
                | Code::Resolve
                | Code::Authentication
                | Code::SSL
        ) {
            return Problem::NotConnected(message);
        }
        Problem::Rejected {
            code: name,
            message,
        }
    }

    /// The problem of a partition whose next message cannot be read. Nothing leaves it out on its own,
    /// so the text says how a person does.
    pub(crate) fn of_damage(damage: &Damage<'_>) -> Problem {
        let Partition { topic, number } = damage.partition;
        let Texts { name, message } = Texts::of(damage.code);
        let reason = match damage.reason {
            "" => &message,
            reason => reason,
        };
        let group = damage.group;
        Problem::Rejected {
            code: name,
            message: format!(
                "the next message of `{topic}/{number}` cannot be read: {reason}; when no member of \
                 the group runs, `kafka-consumer-groups.sh --group {group} --topic {topic}:{number} \
                 --reset-offsets --shift-by 1 --execute` leaves it out"
            ),
        }
    }

    /// `Err` of a new `KafkaError` with this problem.
    pub(crate) fn failure(&self) -> u64 {
        results::err(match self {
            Problem::NotConnected(message) => results::problem(0, Some(message)),
            Problem::TimedOut(message) => results::problem(1, Some(message)),
            Problem::NoTopic(topic) => results::problem(2, Some(topic)),
            Problem::Rejected { code, message } => {
                values::fields(3, &[text::new(code), text::new(message)], 0b11)
            }
        })
    }
}

/// Why a topic does not take a message of `size` bytes.
fn too_large(topic: &str, size: usize) -> String {
    if size > BATCH {
        format!(
            "a message of {size} bytes is too large for the topic `{topic}`: its setting \
             `max.message.bytes` is smaller"
        )
    } else {
        format!(
            "the topic `{topic}` takes less than {BATCH} bytes at once, which is what small messages \
             are sent in together: its setting `max.message.bytes` is smaller"
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rdkafka::error::{KafkaError, RDKafkaErrorCode};

    use super::super::reasons::Reason;
    use super::{Damage, Fate, Problem, Sent};
    use crate::member::Partition;
    use crate::notices::End;

    // [PRG-31] [PRG-133]
    #[test]
    fn errors_of_the_servers_become_the_variants_of_the_program() {
        let of = |code| Problem::about("orders", &KafkaError::MessageProduction(code));
        assert_eq!(
            of(RDKafkaErrorCode::UnknownTopicOrPartition),
            Problem::NoTopic("orders".to_owned())
        );
        assert_eq!(
            of(RDKafkaErrorCode::TopicAuthorizationFailed),
            Problem::Rejected {
                code: "TOPIC_AUTHORIZATION_FAILED".to_owned(),
                message: "the topic `orders`: this program has no right to use it".to_owned(),
            }
        );
        let Problem::Rejected { code, message } = of(RDKafkaErrorCode::InvalidTimestamp) else {
            panic!("an error of a server has another variant");
        };
        assert_eq!(code, "INVALID_TIMESTAMP");
        assert!(message.starts_with("the topic `orders`: "), "{message}");
    }

    // [PRG-133]
    #[test]
    fn a_message_that_was_not_sent_says_why_and_whether_it_may_be_kept() {
        let of = |code, size, fate, why: Option<&str>| {
            let topic = "orders";
            let error = KafkaError::MessageProduction(code);
            Problem::of_sending(&Sent { topic, size }, &error, fate, why.map(str::to_owned))
        };
        let late = RDKafkaErrorCode::MessageTimedOut;
        assert_eq!(
            of(late, 5, Fate::NotKept, Some("a:1: connection refused")),
            Problem::TimedOut("the message was not kept: a:1: connection refused".to_owned())
        );
        assert_eq!(
            of(late, 5, Fate::MayBeKept, None),
            Problem::TimedOut("the message may have been kept".to_owned())
        );
        // [PRG-152]
        assert_eq!(
            of(
                RDKafkaErrorCode::BrokerTransportFailure,
                5,
                Fate::NotKept,
                None
            ),
            Problem::TimedOut("the message was not kept".to_owned())
        );
        let large = |size| {
            let refused = of(
                RDKafkaErrorCode::MessageSizeTooLarge,
                size,
                Fate::NotKept,
                None,
            );
            let Problem::Rejected { code, message } = refused else {
                panic!("{refused:?}");
            };
            assert_eq!(code, "MSG_SIZE_TOO_LARGE");
            message
        };
        assert!(large(2_000_000).starts_with("a message of 2000000 bytes is too large"));
        assert!(large(5).starts_with("the topic `orders` takes less than"));
    }

    // [PRG-133]
    #[test]
    fn a_damaged_message_says_how_to_leave_it_out() {
        let partition = Partition {
            topic: "orders".into(),
            number: 3,
        };
        let problem = Problem::of_damage(&Damage {
            group: "billing",
            partition: &partition,
            code: RDKafkaErrorCode::BadMessage,
            reason: "",
        });
        let Problem::Rejected { message, .. } = problem else {
            panic!("{problem:?}");
        };
        assert!(
            message.contains("--group billing --topic orders:3 --reset-offsets"),
            "{message}"
        );
    }

    // [PRG-133]
    #[test]
    fn connecting_in_vain_gives_the_reason_or_the_time() {
        let of = |reason| Problem::of_connecting(reason, Duration::from_secs(30));
        let late = "no server answered within 30 seconds".to_owned();
        assert_eq!(of(None), Problem::NotConnected(late));
        let refused = Reason::of("a:1", "Connection refused", End::Other);
        let text = "a:1: connection refused, because nothing listens there".to_owned();
        assert_eq!(of(Some(refused)), Problem::NotConnected(text));
    }
}
