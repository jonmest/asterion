//! The numbers that `librdkafka` gives errors, their texts, and whether they go away.

use std::ops::RangeInclusive;

use rdkafka::bindings::{rd_kafka_err2name, rd_kafka_err2str};
use rdkafka::error::RDKafkaErrorCode;
use rdkafka::types::RDKafkaRespErr;

use crate::native;

/// Whether trying again does not help against an error.
pub(crate) fn is_lasting(code: RDKafkaErrorCode) -> bool {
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

/// What an error means where the text of `librdkafka` does not say what to do.
pub(super) fn own_text(code: RDKafkaErrorCode) -> Option<&'static str> {
    use RDKafkaErrorCode as Code;
    const TEXTS: [(Code, &str); 3] = [
        (
            Code::TopicAuthorizationFailed,
            "this program has no right to use it",
        ),
        (
            Code::GroupAuthorizationFailed,
            "this program has no right to use the group",
        ),
        (
            Code::InconsistentGroupProtocol,
            "another member of the group shares out the partitions in another way: every member needs \
             `cooperative-sticky` as its `partition.assignment.strategy`",
        ),
    ];
    let known = TEXTS.iter().find(|(known, _)| *known == code);
    known.map(|(_, text)| *text)
}

/// The numbers that `librdkafka` gives errors: its own are negative, and those of servers positive.
const NUMBERS: RangeInclusive<i32> = -300..=300;

/// What `librdkafka` calls an error.
pub(super) struct Texts {
    /// The name that Kafka gives it, such as `TOPIC_AUTHORIZATION_FAILED`, or nothing if it is not
    /// one of a server.
    pub(super) name: String,
    pub(super) message: String,
}

impl Texts {
    pub(super) fn of(code: RDKafkaErrorCode) -> Texts {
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
