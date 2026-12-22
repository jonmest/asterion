//! What went wrong with Kafka: the variants of `KafkaError` that the client makes.

use std::ops::RangeInclusive;

use asterion_runtime_io::results;
use asterion_runtime_values::{text, values};
use rdkafka::bindings::{rd_kafka_err2name, rd_kafka_err2str};
use rdkafka::error::{KafkaError, RDKafkaErrorCode};
use rdkafka::types::RDKafkaRespErr;

use crate::member::Partition;
use crate::native;
use crate::settings::Settings;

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

    /// The problem of a client that could not connect, with the reason that `librdkafka` gives.
    pub(crate) fn of_connecting(mut reason: String, settings: &Settings) -> Problem {
        if settings.is_encrypted && reason.contains("PLAINTEXT") {
            reason.push_str(
                "; if the server does not speak TLS, `plaintext://` in front of the servers \
                 connects without it",
            );
        } else if settings.is_encrypted && is_about_certificates(&reason) {
            reason.push_str("; `SSL_CERT_FILE` can name a file with more root certificates");
        }
        Problem::NotConnected(reason)
    }

    /// The problem of a message that was not sent. `last` is the last problem of a connection.
    pub(crate) fn of_sending(
        topic: &str,
        error: &KafkaError,
        fate: Fate,
        last: Option<String>,
    ) -> Problem {
        let problem = Problem::about(topic, error);
        let Problem::TimedOut(late) = problem else {
            return problem;
        };
        let kept = match fate {
            Fate::MayBeKept => "the message may have been kept",
            Fate::NotKept => "the message was not kept",
        };
        Problem::TimedOut(format!("{kept}: {}", last.unwrap_or(late)))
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

    /// The problem of a partition whose next message cannot be read, with the reason that
    /// `librdkafka` gives.
    pub(crate) fn of_damage(
        partition: &Partition,
        code: RDKafkaErrorCode,
        reason: &str,
    ) -> Problem {
        let Partition { topic, number } = partition;
        let Texts { name, message } = Texts::of(code);
        let reason = if reason.is_empty() { &message } else { reason };
        Problem::Rejected {
            code: name,
            message: format!("the next message of `{topic}/{number}` cannot be read: {reason}"),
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

/// Whether the reason of a failure names the root certificates, or the setting for them.
fn is_about_certificates(reason: &str) -> bool {
    reason.contains("certificate") || reason.contains("ssl.ca.location")
}

/// The numbers that `librdkafka` gives errors: its own are negative, and those of servers positive.
const NUMBERS: RangeInclusive<i32> = -300..=300;

/// What `librdkafka` calls an error.
struct Texts {
    /// The name that Kafka gives it, such as `TOPIC_AUTHORIZATION_FAILED`, or nothing if it is not
    /// one of a server.
    name: String,
    message: String,
}

impl Texts {
    fn of(code: RDKafkaErrorCode) -> Texts {
        // `rdkafka` gives no number for a code, only the code of a number.
        let numbered = |number: i32| {
            let native = RDKafkaRespErr::try_from(number).ok()?;
            (RDKafkaErrorCode::from(native) == code).then_some((number, native))
        };
        let Some((number, native)) = NUMBERS.into_iter().find_map(numbered) else {
            return Texts {
                name: String::new(),
                message: format!("Kafka gave an error that this program does not know: {code}"),
            };
        };
        // SAFETY: the function takes every value of its type.
        let name = unsafe { rd_kafka_err2name(native) };
        // SAFETY: as above.
        let message = unsafe { rd_kafka_err2str(native) };
        // SAFETY: the names and texts of errors are constants of `librdkafka`.
        let name = unsafe { native::text(name) };
        // SAFETY: as above.
        let message = unsafe { native::text(message) };
        let is_of_server = number > 0;
        Texts {
            name: if is_of_server { name } else { String::new() },
            message,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rdkafka::error::{KafkaError, RDKafkaErrorCode};

    use super::{Fate, Problem};
    use crate::settings::{Login, Settings};

    // [PRG-31]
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
                message: "Broker: Topic authorization failed".to_owned(),
            }
        );
        let late = KafkaError::MessageProduction(RDKafkaErrorCode::MessageTimedOut);
        let last = Some("connection refused".to_owned());
        assert_eq!(
            Problem::of_sending("orders", &late, Fate::NotKept, last),
            Problem::TimedOut("the message was not kept: connection refused".to_owned())
        );
        assert_eq!(
            Problem::of_sending("orders", &late, Fate::MayBeKept, None),
            Problem::TimedOut(
                "the message may have been kept: Local: Message timed out".to_owned()
            )
        );
    }

    // [PRG-31]
    #[test]
    fn a_server_without_tls_is_a_failure_that_says_how_to_go_on() {
        let says_how = |servers| {
            let settings = Settings::new(servers, Login::Nobody, Duration::ZERO)?;
            let reason = "Disconnected: connecting to a PLAINTEXT broker listener?";
            let problem = Problem::of_connecting(reason.to_owned(), &settings);
            Ok(matches!(problem, Problem::NotConnected(text) if text.contains("`plaintext://`")))
        };
        assert_eq!(says_how("a:9092"), Ok::<_, Problem>(true));
        assert_eq!(says_how("plaintext://a:9092"), Ok(false));
    }
}
