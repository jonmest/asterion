//! What `librdkafka` calls when something happens to a member.

use std::sync::Arc;

use rdkafka::config::RDKafkaLogLevel;
use rdkafka::consumer::{BaseConsumer, Consumer as _, ConsumerContext, Rebalance};
use rdkafka::error::{KafkaError, KafkaResult, RDKafkaErrorCode};
use rdkafka::{ClientContext, TopicPartitionList};

use super::lines::Partition;
use super::shared::Shared;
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

fn named(partitions: &TopicPartitionList) -> Vec<Partition> {
    let named = partitions.elements().into_iter();
    named
        .map(|partition| Partition {
            topic: partition.topic().to_owned(),
            number: partition.partition(),
        })
        .collect()
}

/// What `librdkafka` calls when something happens to a member.
pub(super) struct Watcher {
    pub(super) shared: Arc<Shared>,
    pub(super) topics: Vec<String>,
}

impl ClientContext for Watcher {
    fn log(&self, _: RDKafkaLogLevel, _: &str, _: &str) {}

    fn stats_raw(&self, _: &[u8]) {}

    /// Servers that cannot be reached are tried again without an end.
    fn error(&self, error: KafkaError, reason: &str) {
        let Some(code) = error.rdkafka_error_code().filter(|code| is_lasting(*code)) else {
            return;
        };
        let named = |topic: &&String| reason.split(": ").any(|part| part == topic.as_str());
        let topic = self.topics.iter().find(named).map_or("", String::as_str);
        self.shared.fail(Problem::of_code(topic, code));
    }
}

impl ConsumerContext for Watcher {
    fn pre_rebalance(&self, consumer: &Consumer, change: &Rebalance<'_>) {
        match change {
            Rebalance::Assign(partitions) => self.shared.open(named(partitions)),
            Rebalance::Revoke(partitions) if consumer.assignment_lost() => {
                self.shared.lose(&named(partitions));
            }
            Rebalance::Revoke(partitions) => self.shared.hand_over(&named(partitions)),
            Rebalance::Error(_) => {}
        }
    }

    fn commit_callback(&self, result: KafkaResult<()>, _: &TopicPartitionList) {
        if let Err(error) = result {
            self.error(error, "");
        }
    }
}
