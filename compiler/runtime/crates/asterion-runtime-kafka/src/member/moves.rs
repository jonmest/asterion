//! Partitions that come to a member and go to others.
//!
//! A partition goes when the message of it that is in work has ended and the servers know it, so that it
//! does not come twice. While one member holds on to a partition, the others that gave one up wait for
//! it. So the message has `HAND_OVER` to end, and then its function is cut off: the `async.timeout`
//! around it ends (`asterion-runtime-tasks`), and the message comes again to the other member.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use asterion_runtime_io::notices::Notice;
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Limit;
use rdkafka::consumer::Consumer as _;

use super::lines::{InWork, Partition};
use super::queue::Queue;
use super::shared::{Phase, Shared, State, lock};
use super::watcher::Consumer;
use crate::client::topics;
use crate::native;
use crate::notices;
use crate::problems::Problem;
use crate::settings::Start;

/// How long a message that is in work may take to end when its partition is asked for, or when the
/// program stops.
pub(crate) const HAND_OVER: Duration = Duration::from_secs(10);

/// How long a function that was cut off may take to end with its `defer` expressions, and how much
/// longer than `HAND_OVER` a partition waits until the servers know what is done of it.
const CUT_OFF: Duration = Duration::from_secs(1);
const TELL: Duration = Duration::from_secs(3);

/// How long a partition stands still before what was read ahead of it makes room for others, if there is
/// none left (`Counted::is_full`).
const STILL: Duration = Duration::from_secs(5);

/// How long the thread of a member waits for the answer to one question.
pub(super) const QUESTION: Duration = Duration::from_secs(1);

/// Partitions that go to another member as soon as what is in work of them has ended.
pub(super) struct Going {
    partitions: Vec<Partition>,
    /// When the functions that still work on them are cut off.
    until: Instant,
    /// Whether another member has them already.
    are_lost: bool,
}

impl Shared {
    /// Takes partitions that the group gave the member.
    pub(super) fn assigned(self: &Arc<Shared>, consumer: &Consumer, partitions: Vec<Partition>) {
        lock(&self.state).news.moved(Instant::now());
        if self.group.start == Start::Oldest {
            self.read(consumer, &partitions);
            return;
        }
        lock(&self.state).starts.add(partitions, Instant::now());
        // The group has to hear that the member took them, also before it reads them.
        self.read(consumer, &[]);
    }

    /// Reads partitions from the places that the servers know, or else from their first messages.
    pub(super) fn read(self: &Arc<Shared>, consumer: &Consumer, partitions: &[Partition]) {
        let mut state = lock(&self.state);
        // Their lines begin before their first message can come.
        if let Some(consumer) = state.consumer.clone() {
            for partition in partitions {
                let queue = Queue::new(&consumer, partition, Arc::downgrade(self));
                if let Some(queue) = queue {
                    state.lines.open(partition.clone(), Arc::new(queue));
                }
            }
        }
        drop(state);
        // It fails only if the member has them already.
        drop(consumer.incremental_assign(&native::list(partitions)));
        self.came.notify_waiters();
    }

    /// Has `librdkafka` forget what waits of partitions that stand still, and read it again when they go
    /// on.
    pub(super) fn rest(&self, consumer: &Consumer) {
        let now = Instant::now();
        let still = lock(&self.counted).is_full().then_some(STILL);
        let changes = lock(&self.state).lines.changes_of_rest(still, now);
        // Either fails only for a partition that the member does not have any more.
        if !changes.begin.is_empty() {
            drop(consumer.pause(&native::list(&changes.begin)));
        }
        if !changes.end.is_empty() {
            drop(consumer.resume(&native::list(&changes.end)));
        }
    }

    /// Gives no more messages of partitions that go to another member. They go when the message that
    /// is in work has ended and the servers know it, so that it does not come again.
    pub(super) fn close(&self, consumer: &Consumer, partitions: Vec<Partition>) {
        let now = Instant::now();
        let mut state = lock(&self.state);
        state.lines.close(&partitions);
        state.news.moved(now);
        state.going = Some(Going {
            partitions,
            until: now + HAND_OVER,
            are_lost: false,
        });
        let has_ended = state.consumer.is_none();
        drop(state);
        // A task that collects messages leaves those of the partitions.
        self.came.notify_waiters();
        // Nothing comes after the end of the membership that could do it later.
        if has_ended {
            self.let_go(consumer);
        }
    }

    /// Lets partitions go to another member, if there are some and nothing holds them any more.
    pub(super) fn let_go(&self, consumer: &Consumer) {
        let are_lost = consumer.assignment_lost();
        if let Some(going) = &mut lock(&self.state).going {
            going.are_lost |= are_lost;
        }
        self.cut_off();
        let mut state = lock(&self.state);
        if !are_lost && state.holds_on(Instant::now()) {
            return;
        }
        let Some(Going { partitions, .. }) = state.going.take() else {
            return;
        };
        state.lines.let_go(&partitions);
        state.notes.forget(&partitions);
        let forgotten = state.starts.forget(&partitions);
        state.notes.forget_topics(&forgotten.topics);
        let is_leaving = state.phase == Phase::Leaves;
        drop(state);
        if are_lost && !is_leaving && !self.has_lost_a_topic() {
            let next = "its partitions go to other members, and messages that it did not finish \
                        are read again there";
            let notice = Notice::warning(
                "lost",
                "kafka: the servers removed this member from its group",
            )
            .with("group", self.group.name.as_str())
            .with("reason", "they did not hear from it for too long")
            .with("next", next);
            self.notices.say(notice);
        }
        let read = partitions.into_iter();
        let read = read.filter(|partition| !forgotten.unread.contains(partition));
        let read: Vec<Partition> = read.collect();
        // They do not rest any more if they come back. Both fail only if they have gone already.
        drop(consumer.resume(&native::list(&read)));
        drop(consumer.incremental_unassign(&native::list(&read)));
    }

    /// Whether a topic of the group is not there any more. Its partitions are lost then as well, and the
    /// membership ends with a failure that says so.
    fn has_lost_a_topic(&self) -> bool {
        self.group.topics.iter().any(|topic| {
            let found = topics::partitions(&self.asker, topic, QUESTION);
            matches!(found, Err(Problem::NoTopic(_)))
        })
    }

    /// Ends the functions that work on messages whose partitions belong to others, or go and have had
    /// their time. One can be just before its `async.timeout` begins, so this is tried in each turn.
    fn cut_off(&self) {
        let now = Instant::now();
        // Of messages that are in work together, one is named.
        let mut late: BTreeMap<u64, (Limit, String)> = BTreeMap::new();
        let state = lock(&self.state);
        let are_lost = state.going.as_ref().is_some_and(|going| going.are_lost);
        for (partition, work) in state.lines.in_work() {
            if state.is_over(partition, work, now)
                && let Some(limit) = tasks::limit_of(work.task)
            {
                let place = || format!("{partition}/{}", work.offset);
                late.entry(work.task).or_insert_with(|| (limit, place()));
            }
        }
        // Ending one takes a lock of all tasks, under which a message can come back to its line.
        drop(state);
        for (limit, place) in late.into_values() {
            tasks::end_limit(limit);
            if !are_lost {
                let reason = format!(
                    "its partition goes to another member, and it did not end within {}",
                    notices::seconds(HAND_OVER)
                );
                let message = "kafka: the block for a message was cut off";
                let notice = Notice::warning(&format!("cut off {place}"), message)
                    .with("group", self.group.name.as_str())
                    .with("message", place)
                    .with("reason", reason)
                    .with("next", "the message is read again there");
                self.notices.say(notice);
            }
        }
    }
}

impl State {
    /// Whether a function has no more time for its message.
    fn is_over(&self, partition: &Partition, work: InWork, now: Instant) -> bool {
        let is_going = |going: &Going| {
            going.partitions.contains(partition) && (going.are_lost || now >= going.until)
        };
        !work.is_ours || self.going.as_ref().is_some_and(is_going)
    }

    /// Whether the partitions that go to another member have to wait.
    fn holds_on(&self, now: Instant) -> bool {
        let Some(Going {
            partitions, until, ..
        }) = &self.going
        else {
            return true;
        };
        let is_in_work = self.phase != Phase::Leaves && self.lines.is_working_on(partitions);
        let is_untold = !self.notes.are_told_of(partitions);
        self.consumer.is_some()
            && (is_in_work && now < *until + CUT_OFF || is_untold && now < *until + TELL)
    }
}
