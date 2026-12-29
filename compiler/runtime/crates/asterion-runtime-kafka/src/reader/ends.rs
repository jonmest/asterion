//! When a reader has everything that was there when it began.
//!
//! The end of a partition is asked for as it is with transactions that are still open, because the
//! messages behind their beginning are kept as well. But `librdkafka` reads only up to the first one that
//! is open, and says there that the partition is at its end. That word counts only if it comes after the
//! servers said that no transaction before the end is open any more.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::member::{Done, Partition};

/// How far one partition is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Way {
    /// The offset of the next message.
    next: i64,
    end: i64,
    state: State,
}

/// Whether everything of a partition came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// A transaction before the end can still be open.
    Held,
    Free,
    Reached,
}

/// How far a reader is in each partition.
#[derive(Debug)]
pub(super) struct Ends {
    ways: BTreeMap<Partition, Way>,
    since: Instant,
}

impl Ends {
    /// A reader begins at `starts` and has everything at `ends`.
    pub(super) fn new(starts: &[Done], ends: &[Done], now: Instant) -> Ends {
        let ways = starts.iter().map(|start| {
            let end = ends.iter().find(|end| end.partition == start.partition);
            let end = end.map_or(start.next, |end| end.next);
            let way = Way {
                next: start.next,
                end,
                state: if start.next >= end {
                    State::Reached
                } else {
                    State::Held
                },
            };
            (start.partition.clone(), way)
        });
        Ends {
            ways: ways.collect(),
            since: now,
        }
    }

    /// Whether everything came.
    pub(super) fn are_reached(&self) -> bool {
        self.ways.values().all(|way| way.state == State::Reached)
    }

    /// A message came. The answer is whether it was there when the reader began.
    pub(super) fn came(&mut self, partition: &Partition, offset: i64) -> bool {
        let Some(way) = self.ways.get_mut(partition) else {
            return false;
        };
        way.next = offset.saturating_add(1);
        if way.next >= way.end {
            way.state = State::Reached;
        }
        offset < way.end
    }

    /// `librdkafka` says that a partition is at its end.
    pub(super) fn at_end(&mut self, partition: &Partition) {
        if let Some(way) = self.ways.get_mut(partition)
            && way.state == State::Free
        {
            way.state = State::Reached;
        }
    }

    /// The partitions of which nobody knows yet whether a transaction holds them up.
    pub(super) fn held(&self) -> Vec<Partition> {
        let held = self.ways.iter().filter(|(_, way)| way.state == State::Held);
        held.map(|(partition, _)| partition.clone()).collect()
    }

    /// How long a partition has been held up, if one is, for a notice.
    pub(super) fn held_for(&self, now: Instant) -> Option<(Partition, Duration)> {
        let first = self.held().into_iter().next()?;
        Some((first, now.saturating_duration_since(self.since)))
    }

    /// The servers said up to where partitions can be read now. The answer has the places where those go on
    /// that are not held up any more: only then `librdkafka` says again that they are at their end.
    pub(super) fn can_be_read(&mut self, places: &[Done]) -> Vec<Done> {
        let mut free = Vec::new();
        for Done { partition, next } in places {
            if let Some(way) = self.ways.get_mut(partition)
                && way.state == State::Held
                && *next >= way.end
            {
                way.state = State::Free;
                free.push(Done {
                    partition: partition.clone(),
                    next: way.next,
                });
            }
        }
        free
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::Ends;
    use crate::member::{Done, Partition};

    fn places<const N: usize>(places: [i64; N]) -> Vec<Done> {
        let named = places.iter().zip(0..).map(|(next, number)| Done {
            partition: partition(number),
            next: *next,
        });
        named.collect()
    }

    fn partition(number: i32) -> Partition {
        Partition {
            topic: "a".into(),
            number,
        }
    }

    // [PRG-231]
    #[test]
    fn everything_came_when_each_partition_is_at_the_end_it_had() {
        let mut ends = Ends::new(&places([0, 7]), &places([2, 7]), Instant::now());
        assert!(
            !ends.are_reached(),
            "the second one is empty, but not the first"
        );
        assert!(ends.came(&partition(0), 0));
        assert!(ends.came(&partition(0), 1));
        assert!(ends.are_reached());
        assert!(!ends.came(&partition(0), 2), "it came later");
    }

    // [PRG-231]
    #[test]
    fn a_transaction_that_is_open_holds_up_the_end() {
        let mut ends = Ends::new(&places([0]), &places([5]), Instant::now());
        assert!(ends.can_be_read(&places([1])).is_empty());
        assert!(ends.came(&partition(0), 0));
        ends.at_end(&partition(0));
        assert!(
            !ends.are_reached(),
            "what lies behind the transaction is missing"
        );
        assert_eq!(ends.can_be_read(&places([6])), places([1]));
        // The last messages were those of the transaction, which was taken back.
        ends.at_end(&partition(0));
        assert!(ends.are_reached());
    }
}
