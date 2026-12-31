//! What a member says about its group: that the servers do not know it, that messages are gone, and who
//! shares its partitions (PRG-130).

use std::time::{Duration, Instant};

use asterion_runtime_io::notices::Notice;
use rdkafka::consumer::Consumer as _;

use super::lines::Partition;
use super::moves::QUESTION;
use super::notes::Done;
use super::shared::{Phase, Shared, lock};
use super::watcher::Consumer;
use crate::client::topics::{self, Wanted};
use crate::native;
use crate::notices::gone;
use crate::settings::{COUNT, Start};

/// How long the partitions stay as they are before somebody hears of it: several members often come and
/// go together, and what is left to read is counted by then.
const QUIET: Duration = Duration::from_secs(1).saturating_add(COUNT);

/// How many partitions a notice names at most.
const NAMED: usize = 8;

/// Whether partitions came or went that nobody heard of yet.
#[derive(Default)]
pub(super) struct News {
    moved: Option<Instant>,
    /// How often they did so far.
    count: u64,
}

impl News {
    /// Notes that partitions came or went.
    pub(super) fn moved(&mut self, now: Instant) {
        self.moved = Some(now);
        self.count += 1;
    }

    pub(super) const fn count(&self) -> u64 {
        self.count
    }

    /// Whether it is time to say so.
    fn is_due(&self, now: Instant) -> bool {
        let is_quiet = |moved: Instant| now.saturating_duration_since(moved) >= QUIET;
        self.moved.is_some_and(is_quiet)
    }
}

impl Shared {
    /// Says which topics the servers know no place of the group in, and which messages were deleted
    /// before it read them, in all partitions of its topics. Questions that are not answered soon are
    /// left out.
    pub(super) fn say_where_it_begins(&self, consumer: &Consumer, all: &[Partition]) {
        let known = consumer.committed_offsets(native::list(all), QUESTION);
        let Some(known) = known.ok().filter(native::is_whole) else {
            return;
        };
        let ask = |wanted| topics::places(&self.asker, all, wanted, QUESTION);
        let (Some(firsts), Some(ends)) = (ask(Wanted::First), ask(Wanted::End)) else {
            return;
        };
        let mut known = native::done(&known);
        known.retain(|place| place.next >= 0);
        for topic in &self.group.topics {
            let of = |places: &[Done]| {
                let ours = places
                    .iter()
                    .filter(|place| *place.partition.topic == **topic);
                ours.cloned().collect::<Vec<_>>()
            };
            let (known, firsts) = (of(&known), of(&firsts));
            if known.is_empty() {
                self.say_that_it_is_new(topic, between(&firsts, &of(&ends)));
                continue;
            }
            let gone = between(&known, &firsts);
            if gone > 0 {
                let message = "kafka: messages were deleted before the group read them";
                let reason =
                    "the topic keeps them for too short a time, or the group was away for too long";
                let notice = Notice::warning(&gone::deleted(topic), message)
                    .with("group", self.group.name.as_str())
                    .with("topic", topic.as_str())
                    .with("messages", gone)
                    .with("reason", reason);
                self.notices.say(notice);
            }
        }
    }

    /// Says that the servers do not know the group, if that means something for `count` messages.
    fn say_that_it_is_new(&self, topic: &str, count: i64) {
        if count == 0 {
            return;
        }
        let name = &self.group.name;
        let begins = match self.group.start {
            Start::Oldest => "with the oldest message",
            Start::Newest => "with new messages only, and skips the old ones",
            Start::Since(_) => "with the messages after a time",
        };
        let next = "if the group is not new, its name is wrong, or it did not read for so long \
                    that the servers forgot its position";
        let message = "kafka: a group has no position in a topic yet";
        let notice = Notice::warning(&format!("new {name} {topic}"), message)
            .with("group", name.as_str())
            .with("topic", topic)
            .with("messages", count)
            .with("begins", begins)
            .with("next", next);
        self.notices.say(notice);
    }

    /// Says how many members the group has and what this one reads, if that changed a moment ago.
    pub(super) fn say_news(&self, consumer: &Consumer) {
        let now = Instant::now();
        let ours: Vec<Partition> = {
            let mut state = lock(&self.state);
            let is_unsettled = lock(&self.counted).unsettled(now).is_some();
            if state.phase == Phase::Leaves || is_unsettled || !state.news.is_due(now) {
                return;
            }
            state.news.moved = None;
            state.lines.partitions().cloned().collect()
        };
        let name = &self.group.name;
        let members = consumer.fetch_group_list(Some(name), QUESTION).ok();
        let members = members.and_then(|list| Some(list.groups().first()?.members().len()));
        let left: Option<i64> = {
            let counted = lock(&self.counted);
            let left = ours.iter().map(|partition| counted.lag().get(partition));
            left.sum()
        };
        let message = if ours.is_empty() {
            "kafka: this member reads nothing"
        } else {
            "kafka: this member reads partitions"
        };
        let mut notice =
            Notice::info(&format!("group {name}"), message).with("group", name.as_str());
        if let Some(count @ 1..) = members {
            notice = notice.with("members", count);
        }
        if ours.is_empty() {
            notice = notice.with("reason", "every partition has a member already");
        } else {
            notice = notice
                .with("count", ours.len())
                .with("partitions", named(&ours));
            // It is not known for partitions that came since `librdkafka` counted.
            if let Some(left) = left {
                notice = notice.with("messages", left);
            }
        }
        if !self.notices.say(notice) {
            // It was said a moment ago, so it is said later.
            lock(&self.state).news.moved = Some(now);
        }
    }
}

/// How many messages lie between places in the same partitions.
fn between(from: &[Done], to: &[Done]) -> i64 {
    let distances = from.iter().filter_map(|from| {
        let to = to.iter().find(|to| to.partition == from.partition)?;
        Some(to.next.saturating_sub(from.next).max(0))
    });
    distances.sum()
}

/// The names of the first partitions.
fn named(partitions: &[Partition]) -> Vec<String> {
    let first = partitions.iter().take(NAMED);
    first.map(Partition::to_string).collect()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{Done, News, Partition, QUIET, between, named};

    fn partition(number: i32) -> Partition {
        Partition {
            topic: "a".into(),
            number,
        }
    }

    // [PRG-130]
    #[test]
    fn partitions_that_move_are_said_when_they_have_settled() {
        let start = Instant::now();
        let mut news = News::default();
        assert!(!news.is_due(start + QUIET));
        news.moved(start);
        news.moved(start + QUIET / 2);
        assert!(!news.is_due(start + QUIET));
        assert!(news.is_due(start + QUIET * 2));
    }

    // [PRG-130]
    #[test]
    fn a_notice_does_not_grow_with_the_partitions() {
        let some: Vec<Partition> = (0..2).map(partition).collect();
        assert_eq!(named(&some), ["a/0", "a/1"]);
        let many: Vec<Partition> = (0..1000).map(partition).collect();
        assert_eq!(named(&many).len(), 8);
        assert_eq!(named(&many).last().map(String::as_str), Some("a/7"));
    }

    // [PRG-130]
    #[test]
    fn messages_between_places_are_counted_by_partition() {
        let at = |number, next| Done {
            partition: partition(number),
            next,
        };
        assert_eq!(between(&[at(0, 5), at(1, 9)], &[at(1, 7), at(0, 8)]), 3);
    }
}
