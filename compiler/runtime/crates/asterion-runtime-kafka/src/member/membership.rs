//! What the program has of a member: joining, the next message, what is done, and leaving.

use std::collections::BTreeSet;
use std::pin::pin;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_io::reactor;
use asterion_runtime_values::text;
use tokio::sync::{oneshot, watch};
use tokio::time;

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

/// A message on its way to the program. If it does not get there, because its task was cancelled,
/// it is given again.
pub(crate) struct Given {
    shared: Arc<Shared>,
    message: Option<Received>,
}

impl Given {
    /// A new `Some(Received)` of the program, which has the message now.
    pub(crate) fn object(mut self) -> u64 {
        match self.message.take() {
            Some(message) => text::some_object(message.object()),
            None => text::none(),
        }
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
            let partition = message.place.partition();
            lock(&self.shared.state).lines.put_back(&partition, message);
            self.shared.came.notify_waiters();
        }
    }
}

impl Member {
    /// Joins a group. The first messages come when the group has shared out its partitions.
    pub(crate) async fn join(client: &Client, group: Group) -> Result<Member, Problem> {
        let asker = client.sender().await;
        let limit = client.settings.limit;
        // A topic can be named twice.
        let names: BTreeSet<String> = group.topics.iter().cloned().collect();
        let partitions = blocking::run({
            let asker = Arc::clone(&asker);
            move || {
                let mut all = Vec::new();
                for topic in &names {
                    all.extend(topics::partitions(&asker, topic, limit)?);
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
                Taken::Message(message) => {
                    return Ok(Given {
                        shared: Arc::clone(&self.shared),
                        message: Some(message),
                    });
                }
                Taken::Nothing(None) => came.await,
                Taken::Nothing(Some(then)) => {
                    // The first poll can be on a thread that knows no timers.
                    let waited = {
                        let _timers = reactor::tokio().enter();
                        time::timeout_at(then.into(), came)
                    };
                    drop(waited.await);
                }
            }
        }
    }

    /// Notes that a message is done. `task` is the one that says so, or 0.
    pub(crate) fn done(&self, place: &Place, task: u64) {
        let partition = place.partition();
        self.shared.end_work(&partition, task, |state| {
            // Noted under the lock, so that a partition cannot go between the end and the note.
            if state.lines.end(&partition, place.offset) {
                let done = Done {
                    partition: partition.clone(),
                    next: place.offset + 1,
                };
                state.notes.add(done, Instant::now());
            }
        });
    }

    /// Ends the work of `task` on a message that is not done. It comes again after `wait`, and before
    /// every other one of its partition. If the partition goes to another member, or the program stops,
    /// it comes again there, or after the next start.
    pub(crate) fn again(&self, message: Received, wait: Duration, task: u64) {
        let now = Instant::now();
        let from = now.checked_add(wait).unwrap_or(now);
        let (partition, offset) = (message.place.partition(), message.place.offset);
        self.shared.end_work(&partition, task, |state| {
            state.lines.again(&partition, offset, message, from);
        });
    }

    /// What is wrong with the member now, in words.
    pub(crate) fn problems(&self) -> Vec<String> {
        self.shared.problems()
    }

    /// Begins no message any more. The program stops.
    pub(crate) fn finish(&self) {
        let mut state = lock(&self.shared.state);
        state.phase = state.phase.max(Phase::Finishes);
    }

    /// How many messages are in work.
    pub(crate) fn count_in_work(&self) -> usize {
        lock(&self.shared.state).lines.in_work().count()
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

impl Drop for Member {
    fn drop(&mut self) {
        self.shared.end();
    }
}
