//! The messages of one partition that wait in `librdkafka`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

use rdkafka::consumer::base_consumer::PartitionQueue;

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
                shared.came.notify_waiters();
            }
        });
        Some(Queue {
            partition: partition.clone(),
            messages,
            can_have_some,
        })
    }

    /// The next message, without waiting.
    pub(super) fn next(&self) -> Option<Received> {
        // Cleared first: a message that comes from now on sets it again.
        while self.can_have_some.swap(false, Ordering::AcqRel) {
            let message = self.messages.poll(Duration::ZERO)?;
            self.can_have_some.store(true, Ordering::Release);
            // `Watcher::error` heard of an error already.
            if let Ok(message) = message {
                return Some(Received::of(&self.partition, &message));
            }
        }
        None
    }
}
