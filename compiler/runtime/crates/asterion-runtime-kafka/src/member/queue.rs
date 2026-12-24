//! The messages of one partition that wait in `librdkafka`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use rdkafka::consumer::base_consumer::PartitionQueue;
use rdkafka::error::RDKafkaErrorCode;

use super::lines::Partition;
use super::shared::Shared;
use super::watcher::{Consumer, Watcher};
use crate::messages::Received;

/// The messages of a partition that wait.
pub(super) struct Queue {
    partition: Partition,
    messages: PartitionQueue<Watcher>,
    /// Whether there can be some. A thread of `librdkafka` sets it when the first one comes.
    can_have_some: Arc<AtomicBool>,
    /// Whether a message could not be read. The later ones must not come then, because the servers
    /// only know up to where a partition is done.
    is_broken: AtomicBool,
}

impl Queue {
    /// The queue of a partition that is about to belong to the member, which `shared` stands for.
    pub(super) fn new(
        consumer: &Arc<Consumer>,
        partition: &Partition,
        shared: Weak<Shared>,
    ) -> Option<Queue> {
        let mut messages = consumer.split_partition_queue(&partition.topic, partition.number)?;
        let can_have_some = Arc::new(AtomicBool::new(true));
        let flag = Arc::clone(&can_have_some);
        messages.set_nonempty_callback(move || {
            flag.store(true, Ordering::Release);
            if let Some(shared) = shared.upgrade() {
                shared.came.notify_one();
            }
        });
        Some(Queue {
            partition: partition.clone(),
            messages,
            can_have_some,
            is_broken: AtomicBool::new(false),
        })
    }

    /// Whether there can be messages.
    pub(super) fn has_some(&self) -> bool {
        self.can_have_some.load(Ordering::Acquire) && !self.is_broken.load(Ordering::Acquire)
    }

    /// The next message, without waiting. `shared` hears of one that cannot be read. Only one task at a
    /// time looks for one.
    pub(super) fn next(&self, shared: &Shared) -> Option<Received> {
        // Cleared first: a message that comes from now on sets it again.
        while !self.is_broken.load(Ordering::Acquire)
            && self.can_have_some.swap(false, Ordering::AcqRel)
        {
            let message = self.messages.poll(Duration::ZERO)?;
            self.can_have_some.store(true, Ordering::Release);
            let damage = match message {
                Ok(message) => match Received::of(&self.partition, &message) {
                    Some(message) => return Some(message),
                    None => Some(RDKafkaErrorCode::BadMessage),
                },
                Err(error) => {
                    // `Watcher::error` heard the reason just now.
                    shared.fail_if_lasting(&self.partition.topic, &error);
                    error.rdkafka_error_code().filter(|code| is_damage(*code))
                }
            };
            if let Some(code) = damage {
                self.is_broken.store(true, Ordering::Release);
                let reason = shared.take_reason();
                shared.fail_for_damage(&self.partition, code, &reason);
            }
        }
        None
    }
}

/// Whether an error in the queue of a partition means that messages of it cannot be read. After any
/// other one, `librdkafka` tries again on its own.
pub(crate) fn is_damage(code: RDKafkaErrorCode) -> bool {
    use RDKafkaErrorCode as Code;
    matches!(
        code,
        // The checksum or the form of a batch is wrong.
        Code::BadMessage
            | Code::BadCompression
            // A batch has a form or a compression that `librdkafka` does not know.
            | Code::NotImplemented
            | Code::UnsupportedFeature
            // The server found the damage itself.
            | Code::InvalidMessage
            | Code::MessageSizeTooLarge
    )
}
