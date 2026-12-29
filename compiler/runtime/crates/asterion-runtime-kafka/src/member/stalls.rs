//! Partitions that stand still because `librdkafka` takes a damaged batch for one that is cut off.
//!
//! The checksum of a batch does not cover its length. With a length that is too large, a batch seems
//! to go on after the end of the answer. An answer may end like that, so `librdkafka` asks for the
//! same place again, without an end and without a word. A server always sends the first batch
//! whole, so when that goes on for long, the batch is damaged.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rdkafka::statistics::Statistics;

use super::lines::Partition;

/// How long a partition stands still before it counts as damaged. A large batch can need several
/// requests, each with room for twice as much as the one before.
const STUCK: Duration = Duration::from_secs(30);

/// How a partition is read at a moment.
#[derive(Debug, Clone, Copy)]
struct Reading {
    /// The place that is asked for next, and the end of what can be read.
    next: i64,
    end: i64,
    /// How many messages are there and wait for the program.
    waiting: i64,
}

/// The partitions that did not get any further, with their places and since when.
pub(super) struct Stalls {
    /// How many batches were cut off so far.
    cut_off: u64,
    stuck: BTreeMap<Partition, (i64, Instant)>,
}

impl Stalls {
    pub(super) const fn new() -> Stalls {
        Stalls {
            cut_off: 0,
            stuck: BTreeMap::new(),
        }
    }

    /// A partition that stood still for too long, by what `librdkafka` counted.
    pub(super) fn find(&mut self, counted: &Statistics, now: Instant) -> Option<Partition> {
        let cut_off = counted.brokers.values().map(|broker| broker.rxpartial);
        let mut readings = BTreeMap::new();
        for (topic, counted) in &counted.topics {
            for (number, counted) in &counted.partitions {
                let partition = Partition {
                    topic: topic.as_str().into(),
                    number: *number,
                };
                let reading = Reading {
                    next: counted.next_offset,
                    end: counted.ls_offset,
                    waiting: counted.fetchq_cnt,
                };
                if counted.fetch_state == "active" {
                    readings.insert(partition, reading);
                }
            }
        }
        self.look(cut_off.sum(), &readings, now)
    }

    fn look(
        &mut self,
        cut_off: u64,
        readings: &BTreeMap<Partition, Reading>,
        now: Instant,
    ) -> Option<Partition> {
        // Without new batches that are cut off, a partition stands still for another reason, such as
        // a server that cannot be reached.
        let is_damage = cut_off > self.cut_off;
        self.cut_off = cut_off;
        let mut stuck = BTreeMap::new();
        for (partition, Reading { next, end, waiting }) in readings {
            if is_damage && *waiting == 0 && next < end {
                let before = self.stuck.get(partition);
                let before = before.filter(|(place, _)| place == next);
                let since = before.map_or(now, |(_, since)| *since);
                stuck.insert(partition.clone(), (*next, since));
            }
        }
        self.stuck = stuck;
        let is_long = |since: Instant| now.saturating_duration_since(since) >= STUCK;
        let mut long = self.stuck.iter().filter(|(_, (_, since))| is_long(*since));
        long.next().map(|(partition, _)| partition.clone())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    use super::{Reading, STUCK, Stalls};
    use crate::member::Partition;

    fn partition() -> Partition {
        Partition {
            topic: "a".into(),
            number: 1,
        }
    }

    /// Looks at the partition every ten seconds, with what was cut off and where it is read then.
    fn found(looks: &[(u64, i64)], waiting: i64) -> Option<Partition> {
        let start = Instant::now();
        let mut stalls = Stalls::new();
        let mut found = None;
        for (time, (cut_off, next)) in (0..).zip(looks) {
            let reading = Reading {
                next: *next,
                end: 9,
                waiting,
            };
            let readings = BTreeMap::from([(partition(), reading)]);
            found = stalls.look(*cut_off, &readings, start + time * Duration::from_secs(10));
        }
        found
    }

    // [PRG-31]
    #[test]
    fn a_partition_that_stands_still_while_batches_are_cut_off_is_damaged() {
        assert_eq!(STUCK, Duration::from_secs(30));
        assert_eq!(found(&[(1, 5), (2, 5), (3, 5)], 0), None);
        assert_eq!(
            found(&[(1, 5), (2, 5), (3, 5), (4, 5)], 0),
            Some(partition())
        );
        // It got further, or the program has messages of it, or it is at its end.
        assert_eq!(found(&[(1, 5), (2, 5), (3, 6), (4, 6)], 0), None);
        assert_eq!(found(&[(1, 5), (2, 5), (3, 5), (4, 5)], 7), None);
        assert_eq!(found(&[(1, 9), (2, 9), (3, 9), (4, 9)], 0), None);
        // No answer came for a while.
        assert_eq!(found(&[(1, 5), (2, 5), (2, 5), (3, 5)], 0), None);
    }
}
