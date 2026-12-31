//! What the program has of a member: joining, the next message, what is done, and leaving.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::pin::{Pin, pin};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_io::notices::Notice;
use asterion_runtime_io::reactor;
use asterion_runtime_values::{text, values};
use tokio::sync::futures::Notified;
use tokio::sync::{oneshot, watch};
use tokio::time;

use super::batch::{Batch, Part};
use super::lines::{Ends, Partition};
use super::moves::HAND_OVER;
use super::notes::Done;
use super::shared::{Phase, Shared, Taken, lock};
use crate::blocking;
use crate::client::{Client, topics};
use crate::messages::{Place, Received};
use crate::problems::Problem;
use crate::settings::Group;

/// How long the program waits for the end of a membership.
const LEAVE: Duration = Duration::from_secs(15);

/// A member of a group.
pub(crate) struct Member {
    shared: Arc<Shared>,
    /// Hears when the thread of the member has ended.
    left: watch::Receiver<bool>,
    /// When nobody waits for that any longer. A program that stops can ask for the end of a membership
    /// before `consume` does.
    until: OnceLock<Instant>,
}

/// A message on its way to the program, and how often it was tried before. If it does not get there,
/// because its task was cancelled, it is given again.
pub(crate) struct Given {
    shared: Arc<Shared>,
    message: Option<Received>,
    tries: u32,
}

impl Given {
    /// A new `Some((message, tries))` of the program, which has the message now.
    pub(crate) fn object(mut self) -> u64 {
        let Some(message) = self.message.take() else {
            return text::none();
        };
        let made = [message.object(), u64::from(self.tries)];
        text::some_object(values::fields(0, &made, 0b01))
    }

    /// The message, for a test, which has it now.
    #[cfg(test)]
    pub(crate) fn into_message(mut self) -> Option<Received> {
        self.message.take()
    }
}

impl Drop for Given {
    fn drop(&mut self) {
        if let Some(message) = self.message.take() {
            self.shared.put_back(vec![Part {
                partition: message.place.partition(),
                messages: vec![message],
            }]);
        }
    }
}

/// Messages on their way to the program, as for `Given`.
pub(crate) struct GivenBatch {
    shared: Arc<Shared>,
    /// Those of each partition in their order.
    parts: Vec<Part>,
    /// How often the one that was tried most was tried before.
    tries: u32,
}

impl GivenBatch {
    /// A new `Some((messages, tries))` of the program, which has the messages now.
    pub(crate) fn object(mut self) -> u64 {
        let parts = mem::take(&mut self.parts);
        let messages = parts.iter().flat_map(|part| &part.messages);
        let messages: Vec<u64> = messages.map(Received::object).collect();
        let made = [values::object_array(&messages), u64::from(self.tries)];
        text::some_object(values::fields(0, &made, 0b01))
    }

    /// The messages, for a test, which has them now.
    #[cfg(test)]
    pub(crate) fn into_messages(mut self) -> Vec<Received> {
        let parts = mem::take(&mut self.parts);
        parts.into_iter().flat_map(|part| part.messages).collect()
    }
}

impl Drop for GivenBatch {
    fn drop(&mut self) {
        self.shared.put_back(mem::take(&mut self.parts));
    }
}

impl Member {
    /// Joins a group. The first messages come when the group has shared out its partitions.
    pub(crate) async fn join(client: &Client, group: Group) -> Result<Member, Problem> {
        let asker = client.sender().await;
        let limit = client.settings.limit;
        // A topic can be named twice.
        let names: BTreeSet<String> = group.topics.iter().cloned().collect();
        let aside = group.set_aside.clone();
        let partitions = blocking::run({
            let asker = Arc::clone(&asker);
            move || {
                let mut all = Vec::new();
                for topic in &names {
                    all.extend(topics::partitions(&asker, topic, limit)?);
                }
                if let Some(topic) = &aside {
                    topics::partitions(&asker, topic, limit)?;
                }
                Ok(all)
            }
        });
        let partitions = partitions.await?;
        let shared = Arc::new(Shared::new(group, client, asker));
        let (joined, has_joined) = oneshot::channel();
        let (left, has_left) = watch::channel(false);
        // It ends the membership if this function is not waited for any longer.
        let member = Member {
            shared: Arc::clone(&shared),
            left: has_left,
            until: OnceLock::new(),
        };
        let settings = client.settings.clone();
        let thread = thread::Builder::new().name("kafka-member".to_owned());
        let started = thread.spawn(move || {
            shared.live(&settings, &partitions, joined);
            // Nobody waits if the program ended.
            left.send(true).ok();
        });
        let refused =
            |reason: String| Problem::refused(format!("no thread for a member: {reason}"));
        started.map_err(|error| refused(error.to_string()))?;
        let has_joined = has_joined.await;
        has_joined.unwrap_or_else(|_| Err(refused("it stopped".to_owned())))?;
        Ok(member)
    }

    /// Waits for a message of a partition of which none is in work, for a task, or 0 outside of every
    /// task.
    pub(crate) async fn next(&self, task: u64) -> Result<Given, Problem> {
        loop {
            let mut came = pin!(self.shared.came.notified());
            came.as_mut().enable();
            match self.shared.take(task)? {
                Taken::Message(message, tries) => {
                    return Ok(Given {
                        shared: Arc::clone(&self.shared),
                        message: Some(message),
                        tries,
                    });
                }
                Taken::Nothing(then) => wait(came, then).await,
            }
        }
    }

    /// Waits for messages of all partitions, up to so many, or for those that come within `wait` after
    /// the first one. Those that were tried before wait for no others.
    pub(crate) async fn next_batch(
        &self,
        task: u64,
        most: usize,
        wait_for: Duration,
    ) -> Result<GivenBatch, Problem> {
        let mut batch = Batch::new(Arc::clone(&self.shared), most);
        let mut due: Option<Instant> = None;
        loop {
            let mut came = pin!(self.shared.came.notified());
            came.as_mut().enable();
            let next_try = self.shared.fill(task, &mut batch)?;
            let now = Instant::now();
            if batch.is_empty() {
                due = None;
                wait(came, next_try).await;
                continue;
            }
            let until = *due.get_or_insert_with(|| now.checked_add(wait_for).unwrap_or(now));
            if batch.is_full() || batch.was_tried() || now >= until {
                let (parts, tries) = self.shared.give(&mut batch);
                return Ok(GivenBatch {
                    shared: Arc::clone(&self.shared),
                    parts,
                    tries,
                });
            }
            wait(came, Some(until)).await;
        }
    }

    /// Notes that a message is done, and those before it that came with it. `task` is the one that says
    /// so, or 0. Gives back how long they were in work.
    pub(crate) fn done(&self, place: &Place, task: u64) -> Duration {
        let partition = place.partition();
        let now = Instant::now();
        let mut time = Duration::ZERO;
        self.shared.end_work(&partition, task, |state| {
            // Noted under the lock, so that a partition cannot go between the end and the note.
            if let Some(work) = state.lines.end(&partition, place.offset) {
                time = now.saturating_duration_since(work.since);
                if work.is_ours {
                    let done = Done {
                        partition: partition.clone(),
                        next: place.offset + 1,
                    };
                    state.notes.add(done, now);
                }
            }
        });
        time
    }

    /// Ends the work of `task` on messages that are not done. They come again after `wait`, and before
    /// every other one of their partitions. If a partition goes to another member, or the program stops,
    /// they come again there, or after the next start.
    pub(crate) fn again(&self, messages: Vec<Received>, wait: Duration, task: u64) {
        let now = Instant::now();
        let from = now.checked_add(wait).unwrap_or(now);
        let mut parts: BTreeMap<Partition, Vec<Received>> = BTreeMap::new();
        for message in messages {
            parts
                .entry(message.place.partition())
                .or_default()
                .push(message);
        }
        for (partition, messages) in parts {
            let ends = messages
                .first()
                .zip(messages.last())
                .map(|(first, last)| Ends {
                    first: first.place.offset,
                    last: last.place.offset,
                });
            self.shared.end_work(&partition, task, |state| {
                if let Some(ends) = ends {
                    state.lines.again(&partition, ends, messages, from);
                }
            });
        }
    }

    /// How long ago the first try of a message began that is in work. `None` if it belongs to another
    /// member by now.
    pub(crate) fn age(&self, place: &Place) -> Option<Duration> {
        let now = Instant::now();
        let mut state = lock(&self.shared.state);
        let since = state
            .lines
            .tried_since(&place.partition(), place.offset, now)?;
        Some(now.saturating_duration_since(since))
    }

    /// What is wrong with the member now, in words.
    pub(crate) fn problems(&self) -> Vec<String> {
        self.shared.problems()
    }

    pub(crate) fn group(&self) -> &str {
        &self.shared.group.name
    }

    /// How often the partitions of the member changed.
    pub(crate) fn count_changes(&self) -> u64 {
        lock(&self.shared.state).news.count()
    }

    /// How many messages of each partition are not done, as it was a moment ago.
    pub(crate) fn lag(&self) -> Vec<(Partition, i64)> {
        let state = lock(&self.shared.state);
        let ours: Vec<Partition> = state.lines.partitions().cloned().collect();
        drop(state);
        let counted = lock(&self.shared.counted);
        let lag = ours.into_iter().filter_map(|partition| {
            let left = *counted.lag().get(&partition)?;
            Some((partition, left))
        });
        lag.collect()
    }

    /// Begins no message any more. The program stops.
    pub(crate) fn finish(&self) {
        let mut state = lock(&self.shared.state);
        state.phase = state.phase.max(Phase::Finishes);
        drop(state);
        // A task that collects messages puts them back.
        self.shared.came.notify_waiters();
    }

    /// How many messages are in work.
    pub(crate) fn count_in_work(&self) -> usize {
        let state = lock(&self.shared.state);
        let counts = state.lines.in_work().map(|(_, work)| {
            let count = work.last.saturating_sub(work.offset).saturating_add(1);
            usize::try_from(count).unwrap_or(1)
        });
        counts.sum()
    }

    /// Says for how many messages the program waits before it stops, if it does.
    pub(crate) fn say_what_is_in_work(&self) {
        let count = self.count_in_work();
        if count > 0 {
            let message =
                "kafka: some messages are still being handled, and the program stops after them";
            let notice = Notice::info("stopping", message).with("group", self.group());
            let notice = notice.with("messages", count);
            self.shared
                .notices
                .say(notice.with("seconds", HAND_OVER.as_secs()));
        }
    }

    /// Waits until no message is in work, after `finish`, and then ends the membership.
    pub(crate) async fn finished(&self) {
        loop {
            let mut came = pin!(self.shared.came.notified());
            came.as_mut().enable();
            if self.count_in_work() == 0 {
                break;
            }
            came.await;
        }
        self.leave().await;
    }

    /// Ends the membership: tells the servers what is done, and gives the partitions to the other
    /// members at once.
    pub(crate) async fn leave(&self) {
        self.shared.end();
        let until = *self.until.get_or_init(|| Instant::now() + LEAVE);
        let mut left = self.left.clone();
        drop(time::timeout_at(until.into(), left.wait_for(|left| *left)).await);
    }
}

/// Waits until something came, at most until a time if there is one.
async fn wait(came: Pin<&mut Notified<'_>>, until: Option<Instant>) {
    let Some(until) = until else {
        return came.await;
    };
    // The first poll can be on a thread that knows no timers.
    let waited = {
        let _timers = reactor::tokio().enter();
        time::timeout_at(until.into(), came)
    };
    drop(waited.await);
}

impl Drop for Member {
    fn drop(&mut self) {
        self.shared.end();
    }
}
