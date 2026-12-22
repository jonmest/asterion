//! Where a group that wants the newest messages begins to read a topic.
//!
//! `librdkafka` can begin at the end of a partition, but it does so whenever it knows no place in
//! it, also after a crash, so messages would be lost. So the group gets places before it reads: the
//! member that has partition 0 of a topic asks for the ends of all its partitions and notes them at
//! the servers, in one request. Only one member has partition 0, so two that come at the same time
//! do not note different ends. The others wait until places are there. From then on, a partition
//! without a place is one that the topic got later, and it is read from its first message.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rdkafka::consumer::Consumer as _;
use rdkafka::topic_partition_list::{Offset, TopicPartitionList};

use super::lines::Partition;
use super::notes::Done;
use super::shared::{Shared, lock};
use super::watcher::Consumer;
use crate::native;
use crate::problems::Problem;

/// How long the thread of a member waits for the answer to one question.
const QUESTION: Duration = Duration::from_secs(1);

/// How long to wait for the member that has partition 0. It takes a moment, unless that one is a
/// program that knows nothing of this.
const OTHERS: Duration = Duration::from_secs(60);

/// The partitions that a member got and does not read yet, by their topics.
pub(super) struct Starts(BTreeMap<String, Start>);

#[derive(Clone)]
struct Start {
    partitions: Vec<Partition>,
    since: Instant,
    /// Whether this member asked for the ends already, and tells the servers of them.
    has_ends: bool,
}

/// The number of the partition whose member notes the ends.
const FIRST: i32 = 0;

impl Starts {
    pub(super) const fn new() -> Starts {
        Starts(BTreeMap::new())
    }

    /// Adds partitions that the member got.
    pub(super) fn add(&mut self, partitions: Vec<Partition>, now: Instant) {
        for partition in partitions {
            let start = self.0.entry(partition.topic.clone()).or_insert(Start {
                partitions: Vec::new(),
                since: now,
                has_ends: false,
            });
            start.partitions.push(partition);
        }
    }

    /// Forgets partitions that go to another member. The answer has those of them that the member
    /// did not read yet, and the topics whose ends another member notes from now on.
    pub(super) fn forget(&mut self, partitions: &[Partition]) -> Forgotten {
        let mut forgotten = Forgotten::default();
        for partition in partitions {
            let Some(start) = self.0.get_mut(&partition.topic) else {
                continue;
            };
            let Some(place) = start.partitions.iter().position(|one| one == partition) else {
                continue;
            };
            forgotten.unread.push(start.partitions.remove(place));
            if partition.number == FIRST && start.has_ends {
                start.has_ends = false;
                forgotten.topics.push(partition.topic.clone());
            }
            if start.partitions.is_empty() {
                self.0.remove(&partition.topic);
            }
        }
        forgotten
    }
}

/// What `Starts::forget` found.
#[derive(Default)]
pub(super) struct Forgotten {
    pub(super) unread: Vec<Partition>,
    pub(super) topics: Vec<String>,
}

impl Shared {
    /// Begins to read the partitions whose places are known now, and notes the ends of topics that
    /// the group never read.
    pub(super) fn settle(self: &Arc<Shared>, consumer: &Consumer) {
        let starts = lock(&self.state).starts.0.clone();
        for (topic, start) in starts {
            // What was not answered in time is asked again in the next turn.
            let Some(all) = every_partition(consumer, &topic) else {
                continue;
            };
            let Some(has_places) = has_places(consumer, &all) else {
                continue;
            };
            if has_places {
                lock(&self.state).starts.0.remove(&topic);
                self.read(consumer, &start.partitions);
            } else if start.partitions.iter().any(|one| one.number == FIRST) {
                if !start.has_ends {
                    self.note_ends(consumer, &topic, &all);
                }
            } else if start.since.elapsed() > OTHERS {
                self.fail(Problem::refused(format!(
                    "no member of the group noted where to begin with the newest messages of \
                     `{topic}`: every member needs the same `start`"
                )));
            }
        }
    }

    /// Tells the servers of the ends of partitions as the places where the group begins.
    fn note_ends(&self, consumer: &Consumer, topic: &str, all: &[Partition]) {
        let Some(ends) = ends(consumer, all) else {
            return;
        };
        let now = Instant::now();
        let mut state = lock(&self.state);
        for end in ends {
            state.notes.add(end, now);
        }
        if let Some(start) = state.starts.0.get_mut(topic) {
            start.has_ends = true;
        }
    }
}

/// All partitions of a topic.
fn every_partition(consumer: &Consumer, topic: &str) -> Option<Vec<Partition>> {
    let found = consumer.fetch_metadata(Some(topic), QUESTION).ok()?;
    let found = found.topics().first()?;
    let numbers = found.partitions().iter().map(|partition| Partition {
        topic: topic.to_owned(),
        number: partition.id(),
    });
    let all: Vec<Partition> = numbers.collect();
    (!all.is_empty()).then_some(all)
}

/// Whether the servers know a place of the group in one of these partitions.
fn has_places(consumer: &Consumer, all: &[Partition]) -> Option<bool> {
    let known = consumer
        .committed_offsets(native::list(all), QUESTION)
        .ok()?;
    if known.elements().iter().any(|one| one.error().is_err()) {
        return None;
    }
    Some(native::done(&known).iter().any(|place| place.next >= 0))
}

/// The ends of these partitions: the places of the messages that come next.
fn ends(consumer: &Consumer, all: &[Partition]) -> Option<Vec<Done>> {
    let mut asked = native::list(all);
    // In the place of a time, this asks for the end.
    asked.set_all_offsets(Offset::End).ok()?;
    let found: TopicPartitionList = consumer.offsets_for_times(asked, QUESTION).ok()?;
    if found.elements().iter().any(|one| one.error().is_err()) {
        return None;
    }
    let ends = native::done(&found);
    let is_whole = ends.len() == all.len() && ends.iter().all(|end| end.next >= 0);
    is_whole.then_some(ends)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::Starts;
    use crate::member::Partition;

    fn partition(topic: &str, number: i32) -> Partition {
        Partition {
            topic: topic.to_owned(),
            number,
        }
    }

    // [PRG-31]
    #[test]
    fn a_member_without_partition_0_does_not_note_the_ends_any_more() {
        let mut starts = Starts::new();
        let all = vec![partition("a", 0), partition("a", 1), partition("b", 0)];
        starts.add(all, Instant::now());
        if let Some(start) = starts.0.get_mut("a") {
            start.has_ends = true;
        }
        let forgotten = starts.forget(&[partition("a", 1), partition("c", 0)]);
        assert_eq!(forgotten.unread, [partition("a", 1)]);
        assert!(forgotten.topics.is_empty());
        let forgotten = starts.forget(&[partition("a", 0), partition("b", 0)]);
        assert_eq!(forgotten.unread, [partition("a", 0), partition("b", 0)]);
        assert_eq!(forgotten.topics, ["a"]);
        assert!(starts.0.is_empty());
    }
}
