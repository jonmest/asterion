//! Where a group begins to read a topic that wants the newest messages, or those since a time.
//!
//! `librdkafka` can begin at the end of a partition, but it does so whenever it knows no place in
//! it, also after a crash, so messages would be lost. So the group gets places before it reads: the
//! member that has partition 0 of a topic asks for the places in all its partitions and notes them at
//! the servers, in one request. Only one member has partition 0, so two that come at the same time
//! do not note different ones. The others wait until places are there. From then on, a partition
//! without a place is one that the topic got later, and it is read from its first message.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rdkafka::consumer::Consumer as _;

use super::lines::Partition;
use super::moves::QUESTION;
use super::shared::{Shared, lock};
use super::watcher::Consumer;
use crate::client::topics::{self, Wanted};
use crate::native;
use crate::problems::Problem;
use crate::settings;

/// How long to wait for the member that has partition 0. It takes a moment, unless that one is a
/// program that knows nothing of this.
const OTHERS: Duration = Duration::from_secs(60);

/// The partitions that a member got and does not read yet, by their topics.
pub(super) struct Starts(BTreeMap<Arc<str>, Start>);

#[derive(Clone)]
struct Start {
    partitions: Vec<Partition>,
    since: Instant,
    /// Whether this member asked for the places already, and tells the servers of them.
    has_places: bool,
}

/// The number of the partition whose member notes the places.
const FIRST: i32 = 0;

impl Starts {
    pub(super) const fn new() -> Starts {
        Starts(BTreeMap::new())
    }

    /// Adds partitions that the member got.
    pub(super) fn add(&mut self, partitions: Vec<Partition>, now: Instant) {
        for partition in partitions {
            let start = self.0.entry(Arc::clone(&partition.topic)).or_insert(Start {
                partitions: Vec::new(),
                since: now,
                has_places: false,
            });
            start.partitions.push(partition);
        }
    }

    /// Forgets partitions that go to another member. The answer has those of them that the member
    /// did not read yet, and the topics whose places another member notes from now on.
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
            if partition.number == FIRST && start.has_places {
                start.has_places = false;
                forgotten.topics.push(Arc::clone(&partition.topic));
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
    pub(super) topics: Vec<Arc<str>>,
}

impl Shared {
    /// Begins to read the partitions whose places are known now, and notes the places of topics that
    /// the group never read.
    pub(super) fn settle(self: &Arc<Shared>, consumer: &Consumer) {
        let starts = lock(&self.state).starts.0.clone();
        for (topic, start) in starts {
            // What was not answered in time is asked again in the next turn.
            let found = topics::partitions(&self.asker, &topic, QUESTION);
            let Some(all) = found.ok().filter(|all| !all.is_empty()) else {
                continue;
            };
            let Some(has_places) = has_places(consumer, &all) else {
                continue;
            };
            if has_places {
                lock(&self.state).starts.0.remove(&topic);
                self.read(consumer, &start.partitions);
            } else if start.partitions.iter().any(|one| one.number == FIRST) {
                if !start.has_places {
                    self.note_places(&topic, &all);
                }
            } else if start.since.elapsed() > OTHERS {
                self.fail(Problem::refused(format!(
                    "no member of the group noted where to begin with the messages of `{topic}`: \
                     every member needs the same `start`"
                )));
            }
        }
    }

    /// Tells the servers where the group begins in these partitions.
    fn note_places(&self, topic: &str, all: &[Partition]) {
        let wanted = match self.group.start {
            settings::Start::Oldest => Wanted::First,
            settings::Start::Newest => Wanted::End,
            settings::Start::Since(time) => Wanted::Since(time),
        };
        let Some(places) = topics::places(&self.asker, all, wanted, QUESTION) else {
            return;
        };
        let now = Instant::now();
        let mut state = lock(&self.state);
        for place in places {
            state.notes.add(place, now);
        }
        if let Some(start) = state.starts.0.get_mut(topic) {
            start.has_places = true;
        }
    }
}

/// Whether the servers know a place of the group in one of these partitions.
fn has_places(consumer: &Consumer, all: &[Partition]) -> Option<bool> {
    let known = consumer.committed_offsets(native::list(all), QUESTION);
    let known = known.ok().filter(native::is_whole)?;
    Some(native::done(&known).iter().any(|place| place.next >= 0))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::Starts;
    use crate::member::Partition;

    fn partition(topic: &str, number: i32) -> Partition {
        Partition {
            topic: topic.into(),
            number,
        }
    }

    // [PRG-31]
    #[test]
    fn a_member_without_partition_0_does_not_note_the_places_any_more() {
        let mut starts = Starts::new();
        let all = vec![partition("a", 0), partition("a", 1), partition("b", 0)];
        starts.add(all, Instant::now());
        if let Some(start) = starts.0.get_mut("a") {
            start.has_places = true;
        }
        let forgotten = starts.forget(&[partition("a", 1), partition("c", 0)]);
        assert_eq!(forgotten.unread, [partition("a", 1)]);
        assert!(forgotten.topics.is_empty());
        let forgotten = starts.forget(&[partition("a", 0), partition("b", 0)]);
        assert_eq!(forgotten.unread, [partition("a", 0), partition("b", 0)]);
        assert_eq!(forgotten.topics, ["a".into()]);
        assert!(starts.0.is_empty());
    }
}
