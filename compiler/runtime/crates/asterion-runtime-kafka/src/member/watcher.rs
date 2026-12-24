//! What `librdkafka` calls when something happens to a member.

use std::sync::Arc;
use std::time::Instant;

use rdkafka::config::RDKafkaLogLevel;
use rdkafka::consumer::{BaseConsumer, ConsumerContext};
use rdkafka::error::{KafkaError, KafkaResult};
use rdkafka::statistics::Statistics;
use rdkafka::types::RDKafkaRespErr;
use rdkafka::{ClientContext, TopicPartitionList};

use super::shared::{Shared, lock};
use crate::client::reports::CONNECTION;
use crate::native;
use crate::notices::Notice;
use crate::notices::gone::{self, Gone, PLACE};

pub(super) type Consumer = BaseConsumer<Watcher>;

/// What `librdkafka` calls when something happens to a member.
pub(super) struct Watcher {
    pub(super) shared: Arc<Shared>,
}

impl ClientContext for Watcher {
    fn log(&self, _: RDKafkaLogLevel, about: &str, line: &str) {
        if about == CONNECTION {
            let mut counted = lock(&self.shared.counted);
            counted.servers.failed(line, Instant::now());
        } else if about == PLACE
            && let Some(gone) = Gone::read(line)
        {
            let Gone { topic, text } = gone;
            let notice = Notice::warning(&gone::deleted(topic), &text);
            let group = &self.shared.group.name;
            self.shared
                .notices
                .say(notice.of_group(group).of_topic(topic));
        }
    }

    fn stats(&self, counted: Statistics) {
        self.shared.look(&counted);
    }

    /// The text can name a topic, which nothing else does. Without one, who asked for messages when this
    /// was called knows more: `Queue::next` the partition, and `Shared::turn` that it is about the group.
    fn error(&self, error: KafkaError, reason: &str) {
        self.shared.note_reason(reason);
        let named = |topic: &&String| reason.split(": ").any(|part| part == topic.as_str());
        if let Some(topic) = self.shared.group.topics.iter().find(named) {
            self.shared.fail_if_lasting(topic, &error);
        }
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
        let Err(error) = result else {
            return self.shared.heard(&native::done(list));
        };
        self.shared.heard(&[]);
        // The error is that of one of the partitions, such as one whose topic was deleted.
        let elements = list.elements();
        let refused = elements.iter().find(|one| one.error().is_err());
        let topic = refused.map_or("", |one| one.topic());
        self.shared.fail_if_lasting(topic, &error);
    }
}
