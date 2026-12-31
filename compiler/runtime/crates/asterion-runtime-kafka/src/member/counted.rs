//! What follows from what `librdkafka` counts, every five seconds: which servers are away, what is left
//! to read, what stands still, and what is wrong with the member now.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use asterion_runtime_io::notices::Notice;
use asterion_runtime_panics::notes::Level;
use rdkafka::error::RDKafkaErrorCode;
use rdkafka::statistics::{Partition as CountedPartition, Statistics};

use super::lines::Partition;
use super::shared::{Shared, lock};
use super::stalls::Stalls;
use crate::notices::{self, Servers};
use crate::settings::{PER_MESSAGE, READ_AHEAD};

/// How long a transaction that is still open holds up a partition before somebody hears of it.
const HELD: Duration = Duration::from_secs(30);

/// How much longer than its limit a message is in work before somebody hears of it. Setting it aside can
/// take as long as sending a message.
const MORE_WORK: Duration = Duration::from_secs(40);

/// How long the same message is tried again before it counts as a problem.
const TROUBLE: Duration = Duration::from_secs(60);

/// How long a member may be without partitions from its group before somebody hears of it, and before it
/// counts as a problem. After an outage of all servers, 45 seconds are usual.
const UNSETTLED: Duration = Duration::from_secs(20);
const UNSETTLED_FOR_LONG: Duration = Duration::from_secs(120);

/// Something that stands still.
struct Still {
    /// What the log hears of it.
    notice: Notice,
    /// The same in a sentence, for whoever asks what is wrong.
    problem: String,
}

/// What `librdkafka` counted last, and what follows from it.
pub(super) struct Counted {
    pub(super) servers: Servers,
    stalls: Stalls,
    /// How many messages of each partition are not done.
    lag: BTreeMap<Partition, i64>,
    /// Partitions that a transaction holds up, where, and since when.
    held: BTreeMap<Partition, (i64, Instant)>,
    /// Since when the group does not say which partitions the member has, and whether its server is
    /// known and answers.
    unsettled: Option<Instant>,
    has_group: bool,
    /// How many bytes wait for the program, and how many the server with the most partitions can have.
    waiting: usize,
    room: usize,
}

impl Counted {
    /// Nothing was counted yet. `servers` are the addresses that the program has.
    pub(super) fn new(servers: &str) -> Counted {
        Counted {
            servers: Servers::new(servers),
            stalls: Stalls::new(),
            lag: BTreeMap::new(),
            held: BTreeMap::new(),
            unsettled: None,
            has_group: false,
            waiting: 0,
            room: READ_AHEAD,
        }
    }

    /// How many messages of all partitions of the member are not done, as it was a moment ago.
    pub(super) fn lag(&self) -> &BTreeMap<Partition, i64> {
        &self.lag
    }

    /// How long the group has not said which partitions the member has. `None` if it has.
    pub(super) fn unsettled(&self, now: Instant) -> Option<Duration> {
        self.unsettled
            .map(|since| now.saturating_duration_since(since))
    }

    /// Whether so much waits that partitions which stand still have to make room for others. That is so
    /// before `librdkafka` asks for no more, because it was counted a moment ago.
    pub(super) fn is_full(&self) -> bool {
        self.waiting >= self.room / 2
    }

    /// Notes what `librdkafka` counted, but for the servers.
    fn note(&mut self, counted: &Statistics, now: Instant) {
        self.lag.clear();
        let mut held = BTreeMap::new();
        let mut waiting = 0;
        for (topic, counted) in &counted.topics {
            let partitions = counted.partitions.iter();
            let read = partitions.filter(|(_, one)| one.fetch_state == "active");
            for (number, counted) in read {
                let partition = Partition {
                    topic: topic.as_str().into(),
                    number: *number,
                };
                if is_held(counted) {
                    let place = counted.ls_offset;
                    let before = self.held.get(&partition).filter(|(at, _)| *at == place);
                    let since = before.map_or(now, |(_, since)| *since);
                    held.insert(partition.clone(), (place, since));
                }
                self.lag.insert(partition, left(counted));
                let size = usize::try_from(counted.fetchq_size).unwrap_or(usize::MAX);
                let count = usize::try_from(counted.fetchq_cnt).unwrap_or_default();
                waiting += size.saturating_add(count * PER_MESSAGE);
            }
        }
        self.held = held;
        // Each server has the same part of the limit.
        let up = counted
            .brokers
            .values()
            .filter(|broker| broker.state == "UP");
        self.waiting = waiting;
        self.room = READ_AHEAD / up.count().max(1);
        let group = counted.cgrp.as_ref();
        self.has_group = group.is_some_and(|group| group.state == "up");
        let is_settled = self.has_group && group.is_some_and(|group| group.join_state == "steady");
        self.unsettled = (!is_settled).then(|| self.unsettled.unwrap_or(now));
    }

    /// The partitions that a transaction holds up for long.
    fn held_up(&self, now: Instant) -> Vec<Still> {
        let long = self.held.iter().filter_map(|(partition, (place, since))| {
            let time = now.saturating_duration_since(*since);
            let shown = || {
                let message = "kafka: a transaction of another program that was not ended blocks a \
                               partition";
                let notice = Notice::warning(&format!("transaction {partition}/{place}"), message)
                    .with("topic", &*partition.topic)
                    .with("message", format!("{partition}/{place}"))
                    .with("seconds", time.as_secs())
                    .with(
                        "next",
                        "the messages after it are read when that transaction ends",
                    );
                let problem = format!(
                    "a transaction of another program that was not ended has blocked {partition} \
                     at {place} for {}: the messages after it are read when that transaction ends",
                    notices::seconds(time)
                );
                Still { notice, problem }
            };
            (time >= HELD).then(shown)
        });
        long.collect()
    }
}

/// Whether there are messages behind the place up to which a partition can be read, which is the
/// beginning of a transaction that is still open, and everything before it was read.
fn is_held(counted: &CountedPartition) -> bool {
    counted.ls_offset >= 0
        && counted.ls_offset < counted.hi_offset
        && counted.next_offset >= counted.ls_offset
}

/// How many messages of a partition are not done. Where nothing is done yet, all of them are left.
fn left(counted: &CountedPartition) -> i64 {
    let done = counted.committed_offset.max(counted.lo_offset).max(0);
    counted.ls_offset.saturating_sub(done).max(0)
}

impl Shared {
    /// Looks at what `librdkafka` counted, says what a person should hear of, and fails if the
    /// messages of a partition cannot be read any further.
    pub(super) fn look(&self, statistics: &Statistics) {
        let now = Instant::now();
        let mut counted = lock(&self.counted);
        counted
            .servers
            .look(statistics.brokers.values(), &self.notices, now);
        counted.note(statistics, now);
        let held_up = counted.held_up(now).into_iter();
        let mut still: Vec<Notice> = held_up.map(|still| still.notice).collect();
        if let Some(time) = counted.unsettled(now).filter(|time| *time >= UNSETTLED)
            && counted.has_group
        {
            let message = "kafka: a group has not shared out its partitions";
            let reason =
                "it waits for a member that does not answer, which counts as gone after 45 seconds";
            let notice = Notice::warning("unsettled", message).with("seconds", time.as_secs());
            still.push(notice.with("reason", reason));
        }
        let damaged = counted.stalls.find(statistics, now);
        drop(counted);
        still.extend(self.long_work(now).into_iter().map(|still| still.notice));
        for notice in still {
            self.notices
                .say(notice.with("group", self.group.name.as_str()));
        }
        if let Some(partition) = damaged {
            let reason = "the length of its batch is damaged";
            self.fail_for_damage(&partition, RDKafkaErrorCode::BadMessage, reason);
        }
    }

    /// The messages that are in work for long.
    fn long_work(&self, now: Instant) -> Vec<Still> {
        let state = lock(&self.state);
        let long = state.lines.in_work().filter_map(|(partition, work)| {
            let time = now.saturating_duration_since(work.since);
            let since_asked = now.saturating_duration_since(work.asked);
            if since_asked < self.group.within.saturating_add(MORE_WORK) && work.is_ours {
                return None;
            }
            let place = format!("{partition}/{}", work.offset);
            let (level, reason) = if work.is_ours {
                let reason = "its block goes on although it was cancelled, because it only computes or a \
                              `defer` waits, and its partition waits for it";
                (Level::Warning, reason)
            } else {
                let reason = "its partition belongs to another member, and its block could not be cut off";
                (Level::Error, reason)
            };
            let message = "kafka: the block for a message has been running for too long";
            let notice = Notice::new(level, &format!("in work {place}"), message)
                .with("message", place.as_str())
                .with("seconds", time.as_secs())
                .with("reason", reason);
            let time = notices::seconds(time);
            let problem = format!("the block for the message {place} has been running for {time}: \
                                   {reason}");
            Some(Still { notice, problem })
        });
        long.collect()
    }

    /// What is wrong with the member now, in words.
    pub(super) fn problems(&self) -> Vec<String> {
        let now = Instant::now();
        let name = &self.group.name;
        let counted = lock(&self.counted);
        let mut found = counted.servers.problems(now);
        found.extend(counted.held_up(now).into_iter().map(|still| still.problem));
        let unsettled = counted.unsettled(now).unwrap_or_default();
        drop(counted);
        if unsettled >= UNSETTLED_FOR_LONG {
            let time = notices::seconds(unsettled);
            found.push(format!(
                "the group `{name}` has not answered this member for {time}"
            ));
        }
        found.extend(self.long_work(now).into_iter().map(|still| still.problem));
        let state = lock(&self.state);
        let untold = state.notes.waiting(now);
        if untold >= UNSETTLED_FOR_LONG {
            let time = notices::seconds(untold);
            found.push(format!(
                "the servers have not noted for {time} which messages the group `{name}` is done \
                 with"
            ));
        }
        for (partition, trouble) in state.lines.troubles() {
            let time = now.saturating_duration_since(trouble.since);
            if time >= TROUBLE {
                let (tries, time) = (trouble.tries, notices::seconds(time));
                found.push(format!(
                    "the message {partition}/{} failed {tries} times in {time}",
                    trouble.offset
                ));
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::Instant;

    use rdkafka::statistics::{ConsumerGroup, Partition as CountedPartition, Statistics, Topic};

    use super::{Counted, HELD, UNSETTLED};

    /// What is counted of one partition of `orders`.
    fn statistics(partition: CountedPartition, join_state: &str) -> Statistics {
        let topic = Topic {
            partitions: HashMap::from([(0, partition)]),
            ..Topic::default()
        };
        Statistics {
            topics: HashMap::from([("orders".to_owned(), topic)]),
            cgrp: Some(ConsumerGroup {
                state: "up".to_owned(),
                join_state: join_state.to_owned(),
                ..ConsumerGroup::default()
            }),
            ..Statistics::default()
        }
    }

    fn read_to(next: i64, end: i64, last: i64) -> CountedPartition {
        CountedPartition {
            fetch_state: "active".to_owned(),
            next_offset: next,
            committed_offset: -1001,
            lo_offset: 2,
            ls_offset: end,
            hi_offset: last,
            ..CountedPartition::default()
        }
    }

    // [PRG-130]
    #[test]
    fn what_is_left_counts_from_the_first_message_until_something_is_done() {
        let now = Instant::now();
        let mut counted = Counted::new("a:1");
        let mut partition = read_to(9, 10, 10);
        counted.note(&statistics(partition.clone(), "steady"), now);
        assert_eq!(counted.lag().values().copied().collect::<Vec<_>>(), [8]);
        partition.committed_offset = 7;
        counted.note(&statistics(partition, "steady"), now);
        assert_eq!(counted.lag().values().copied().collect::<Vec<_>>(), [3]);
        assert!(counted.unsettled.is_none());
    }

    // [PRG-130]
    #[test]
    fn a_transaction_that_is_left_open_is_seen_after_a_while() {
        let start = Instant::now();
        let mut counted = Counted::new("a:1");
        for time in [start, start + HELD] {
            counted.note(&statistics(read_to(10, 10, 14), "steady"), time);
        }
        assert!(counted.held_up(start + HELD / 2).is_empty());
        let texts: Vec<_> = counted
            .held_up(start + HELD)
            .into_iter()
            .map(|one| one.problem)
            .collect();
        assert!(matches!(&texts[..], [text] if text.contains("orders/0 at 10 for 30 seconds")));
        // The program has not read up to it yet, or the transaction ended.
        for partition in [read_to(8, 10, 14), read_to(14, 14, 14)] {
            counted.note(&statistics(partition, "steady"), start + HELD);
            assert!(counted.held_up(start + HELD * 2).is_empty());
        }
    }

    // [PRG-130]
    #[test]
    fn a_group_that_does_not_answer_is_known_since_when() {
        let start = Instant::now();
        let mut counted = Counted::new("a:1");
        for time in [start, start + UNSETTLED] {
            counted.note(&statistics(read_to(1, 1, 1), "wait-join"), time);
        }
        assert_eq!(counted.unsettled, Some(start));
    }
}
