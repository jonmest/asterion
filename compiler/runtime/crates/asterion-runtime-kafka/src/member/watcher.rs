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
use crate::notices;

pub(super) type Consumer = BaseConsumer<Watcher>;

/// What `librdkafka` calls the lines in its log about places that are not there any more.
const PLACE: &str = "OFFSET";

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
            self.shared.notices.say(&deleted(topic), &text);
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

/// What a notice about deleted messages of a topic is about.
pub(super) fn deleted(topic: &str) -> String {
    format!("deleted {topic}")
}

/// Messages that were deleted before the member read them.
struct Gone<'line> {
    topic: &'line str,
    text: String,
}

impl Gone<'_> {
    /// Reads a line such as `orders [3]: offset reset (at offset 5 (leader epoch 0), broker 1) to
    /// cached BEGINNING offset 9 (leader epoch -1): fetch failed due to requested offset not available`.
    fn read(line: &str) -> Option<Gone<'_>> {
        let line = match line.strip_prefix("[thrd:") {
            Some(rest) => rest.split_once("]: ")?.1,
            None => line,
        };
        let (partition, rest) = line.split_once(": offset reset (at ")?;
        let (topic, partition) = partition.split_once(" [")?;
        let partition = partition.trim_end_matches(']');
        let number = |text: &str| {
            let digits = text.split(|sign: char| !sign.is_ascii_digit()).next()?;
            digits.parse::<i64>().ok()
        };
        let from = rest.strip_prefix("offset ").and_then(number)?;
        let to = rest
            .split_once("BEGINNING offset ")
            .and_then(|(_, rest)| number(rest));
        let text = match to {
            Some(to) if to >= from => format!(
                "{} from {topic}/{partition}/{from} on were deleted before this member read them: \
                 the topic keeps them for too short a time",
                notices::messages(to - from)
            ),
            _ => format!(
                "there is no message {topic}/{partition}/{from}, where the group was, so it goes on \
                 with the first one that is there"
            ),
        };
        Some(Gone { topic, text })
    }
}

#[cfg(test)]
mod tests {
    use super::Gone;

    // [PRG-130]
    #[test]
    fn a_line_says_how_many_messages_are_gone() {
        let read = |line| Gone::read(line).map(|gone| gone.text);
        let line = "[thrd:main]: orders [3]: offset reset (at offset 5 (leader epoch 0), broker 1) to \
                    cached BEGINNING offset 9 (leader epoch -1): fetch failed: Broker: Offset out of \
                    range";
        let text = read(line).unwrap_or_default();
        assert!(
            text.starts_with("4 messages from orders/3/5 on were deleted"),
            "{text}"
        );
        let line = "orders [3]: offset reset (at offset 5, broker 1) to BEGINNING: fetch failed";
        let text = read(line).unwrap_or_default();
        assert!(text.starts_with("there is no message orders/3/5"), "{text}");
        assert_eq!(read("something else"), None);
    }
}
