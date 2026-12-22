//! What `librdkafka` calls when something happens to a member.

use std::sync::Arc;

use rdkafka::config::RDKafkaLogLevel;
use rdkafka::consumer::{BaseConsumer, ConsumerContext};
use rdkafka::error::{KafkaError, KafkaResult, RDKafkaErrorCode};
use rdkafka::statistics::Statistics;
use rdkafka::types::RDKafkaRespErr;
use rdkafka::{ClientContext, TopicPartitionList};

use super::shared::Shared;
use crate::native;
use crate::problems::Problem;

pub(super) type Consumer = BaseConsumer<Watcher>;

/// Whether trying again does not help against an error.
pub(super) fn is_lasting(code: RDKafkaErrorCode) -> bool {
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

/// What `librdkafka` calls when something happens to a member.
pub(super) struct Watcher {
    pub(super) shared: Arc<Shared>,
    pub(super) topics: Vec<String>,
}

impl ClientContext for Watcher {
    fn log(&self, _: RDKafkaLogLevel, _: &str, _: &str) {}

    /// They are only looked at for partitions that stand still.
    fn stats(&self, counted: Statistics) {
        self.shared.look_for_damage(&counted);
    }

    /// Servers that cannot be reached are tried again without an end.
    fn error(&self, error: KafkaError, reason: &str) {
        self.shared.note_reason(reason);
        let Some(code) = error.rdkafka_error_code().filter(|code| is_lasting(*code)) else {
            return;
        };
        let named = |topic: &&String| reason.split(": ").any(|part| part == topic.as_str());
        let topic = self.topics.iter().find(named).map_or("", String::as_str);
        self.shared.fail(Problem::of_code(topic, code));
    }
}

impl ConsumerContext for Watcher {
    fn rebalance(
        &self,
        consumer: &Consumer,
        change: RDKafkaRespErr,
        list: &mut TopicPartitionList,
    ) {
        let partitions = native::partitions(list);
        if change == RDKafkaRespErr::RD_KAFKA_RESP_ERR__ASSIGN_PARTITIONS {
            self.shared.assigned(consumer, partitions);
        } else {
            self.shared.close(consumer, partitions);
        }
    }

    fn commit_callback(&self, result: KafkaResult<()>, list: &TopicPartitionList) {
        match result {
            Ok(()) => self.shared.heard(&native::done(list)),
            Err(error) => {
                self.shared.heard(&[]);
                self.error(error, "");
            }
        }
    }
}
